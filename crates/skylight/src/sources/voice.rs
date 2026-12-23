//! Who is in the user's voice channel and who is talking, told by the voice
//! chat app itself over its local pipe. No sound is read here. Needs the
//! user's permission once, asked by the chat app.

use super::apps::exe;
use super::media::{decode, Art};
use super::{post, web, Event};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use windows::core::{Error, Result, HSTRING};
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference};
use windows::Win32::Foundation::*;
use windows::Win32::Security::Cryptography::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::Pipes::GetNamedPipeServerProcessId;
use windows::Win32::System::Threading::*;
use windows::Win32::System::IO::*;

/// This app as registered with the chat service. Not a secret.
pub const APP: &str = "1584995111119355997";
/// Where the service would send a browser; here it only has to match.
const BACK: &str = "http://127.0.0.1";
const SCOPES: [&str; 3] = ["rpc", "rpc.voice.read", "rpc.voice.write"];
const HOST: &str = "discord.com";
const PICTURES: &str = "cdn.discordapp.com";
/// Events that belong to one channel.
const LIVE: [&str; 5] =
    ["SPEAKING_START", "SPEAKING_STOP", "VOICE_STATE_CREATE", "VOICE_STATE_UPDATE", "VOICE_STATE_DELETE"];
/// Wait before looking for the chat app again.
const AGAIN: u32 = 10_000;

#[derive(Clone, Default)]
pub struct Person {
    pub id: String,
    pub name: String,
    pub picture: Option<Arc<Art>>,
    pub muted: bool,
    pub deaf: bool,
    pub talking: bool,
}

#[derive(Clone, Default)]
pub struct Room {
    id: String,
    server_id: String,
    pub name: String,
    pub server: String,
    /// Picture of the server. Private calls have none.
    pub icon: Option<Arc<Art>>,
    pub people: Vec<Person>,
    /// Id of the user.
    pub me: String,
    pub muted: bool,
    pub deaf: bool,
    /// The chat app did not accept the last change.
    pub refused: bool,
    /// Unix seconds.
    pub since: i64,
    /// The chat app.
    pub path: String,
    pub pids: Vec<u32>,
}

impl Room {
    fn person(&mut self, id: &str) -> Option<&mut Person> {
        self.people.iter_mut().find(|p| p.id == id)
    }

    /// Adds or updates someone. Gives the path of a picture to fetch.
    fn state(&mut self, d: &Value) -> Option<(String, String)> {
        let user = &d["user"];
        let id = user["id"].as_str()?.to_string();
        let flag = |k: &str| d["voice_state"][k].as_bool().unwrap_or(false);
        let name = [&d["nick"], &user["global_name"], &user["username"]]
            .into_iter().filter_map(Value::as_str).find(|n| !n.is_empty()).unwrap_or("Someone").to_string();
        let (muted, deaf) = (flag("mute") || flag("self_mute"), flag("deaf") || flag("self_deaf"));
        let new = self.person(&id).is_none();
        if new {
            self.people.push(Person { id: id.clone(), ..Default::default() });
        }
        let p = self.person(&id)?;
        (p.name, p.muted, p.deaf) = (name, muted, deaf);
        // Someone who mutes in the middle of a word is no longer heard.
        p.talking &= !muted;
        let hash = user["avatar"].as_str().filter(|_| new)?;
        plain(&id).then(|| plain(hash)).filter(|ok| *ok)?;
        Some((id.clone(), format!("/avatars/{id}/{hash}.png?size=64")))
    }

    /// Follows one live event. False when nothing changed.
    fn live(&mut self, event: &str, d: &Value) -> bool {
        match event {
            "SPEAKING_START" | "SPEAKING_STOP" => {
                let on = event == "SPEAKING_START";
                match d["user_id"].as_str().and_then(|id| self.person(id)) {
                    Some(p) if p.talking != on => p.talking = on,
                    _ => return false,
                }
            }
            "VOICE_STATE_DELETE" => {
                let id = d["user"]["id"].as_str().unwrap_or_default();
                self.people.retain(|p| p.id != id);
            }
            _ => return false,
        }
        true
    }
}

/// Safe to put into an address.
fn plain(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Name of the chat app, from the address of its service.
pub fn name() -> String {
    super::ai::name(HOST.split('.').next().unwrap_or_default())
}

/// True for the chat app itself, in any of its versions.
pub fn is(path: &str) -> bool {
    super::apps::stem(path).starts_with(HOST.split('.').next().unwrap_or_default())
}

/// What mute and deafen become when one of them is pressed. Speaking needs
/// hearing, so un-muting ends both, the way the chat app does it.
fn press((muted, deaf): (bool, bool), deafen: bool) -> (bool, bool) {
    match (deafen, deaf) {
        (true, _) => (muted, !deaf),
        (false, true) => (false, false),
        (false, false) => (!muted, false),
    }
}

enum Do {
    Link,
    Unlink,
    /// The user pressed mute, or deafen.
    Press(bool),
    /// A picture arrived for a person, or for the server.
    Picture(String, Arc<Art>),
}

/// Sends wishes to the worker.
#[derive(Clone)]
pub struct Remote {
    send: Sender<Do>,
    wake: isize,
}

impl Remote {
    fn tell(&self, what: Do) {
        let _ = self.send.send(what);
        let _ = unsafe { SetEvent(HANDLE(self.wake as _)) };
    }
    /// Asks the chat app for permission.
    pub fn link(&self) { self.tell(Do::Link) }
    pub fn unlink(&self) { self.tell(Do::Unlink) }
    pub fn mute(&self) { self.tell(Do::Press(false)) }
    pub fn deafen(&self) { self.tell(Do::Press(true)) }
}

/// `side` is the size of pictures in pixels.
pub fn start(side: u32) -> Result<Remote> {
    let wake = unsafe { CreateEventW(None, false, false, None)? }.0 as isize;
    let (send, wishes) = channel();
    let remote = Remote { send, wake };
    let own = remote.clone();
    std::thread::spawn(move || {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        Worker { wishes, remote: own, side, pipe: None, asking: false, renewed: false, me: String::new(), room: None, set: (false, false), sent: 0, refused: false }.run()
    });
    Ok(remote)
}

struct Worker {
    wishes: Receiver<Do>,
    remote: Remote,
    side: u32,
    pipe: Option<Pipe>,
    /// The user wants to connect and has not been asked yet.
    asking: bool,
    /// The sign-in was already renewed on this connection.
    renewed: bool,
    me: String,
    room: Option<Room>,
    /// The user's own mute and deafen switches.
    set: (bool, bool),
    /// Changes the chat app has not answered yet.
    sent: u32,
    refused: bool,
}

impl Worker {
    fn run(mut self) {
        loop {
            let wanted = self.asking || linked();
            if self.pipe.is_none() && wanted {
                self.pipe = Pipe::open().ok();
                self.renewed = false;
                match &mut self.pipe {
                    Some(p) => { let _ = p.send(0, &json!({ "v": 1, "client_id": APP })); }
                    None if self.asking => self.failed(&format!("Open {} first, then try again", name())),
                    None => {}
                }
            }
            let wake = HANDLE(self.remote.wake as _);
            match &mut self.pipe {
                Some(pipe) => match pipe.wait(wake) {
                    Ok(messages) => {
                        for (op, m) in messages {
                            self.message(op, m);
                        }
                    }
                    Err(_) => {
                        self.close();
                        if self.asking {
                            self.failed(&format!("{} closed the connection", name()));
                        }
                        unsafe { WaitForSingleObject(wake, AGAIN) };
                    }
                },
                None => {
                    unsafe { WaitForSingleObject(wake, if linked() { AGAIN } else { INFINITE }) };
                }
            }
            while let Ok(wish) = self.wishes.try_recv() {
                self.wish(wish);
            }
        }
    }

    fn close(&mut self) {
        self.pipe = None;
        self.sent = 0;
        self.leave();
    }

    fn leave(&mut self) {
        if self.room.take().is_some() {
            post(Event::Voice(None));
        }
    }

    fn failed(&mut self, why: &str) {
        self.asking = false;
        post(Event::Linked(Some(why.into())));
    }

    fn wish(&mut self, wish: Do) {
        match wish {
            Do::Link => {
                self.asking = true;
                // A new connection starts with the question.
                self.close();
            }
            Do::Unlink => {
                self.asking = false;
                self.close();
                forget();
                post(Event::Linked(None));
            }
            Do::Press(deafen) => {
                if self.pipe.is_none() {
                    return;
                }
                let (old, new) = (self.set, press(self.set, deafen));
                let mut change = json!({});
                if new.0 != old.0 { change["mute"] = new.0.into(); }
                if new.1 != old.1 { change["deaf"] = new.1.into(); }
                // Shown at once; the answer corrects it if need be.
                self.sent += 1;
                self.refused = false;
                self.set = new;
                self.show();
                self.ask("SET_VOICE_SETTINGS", change, None);
            }
            Do::Picture(id, art) => {
                let Some(room) = &mut self.room else { return };
                if id == room.server_id {
                    room.icon = Some(art);
                } else if let Some(p) = room.person(&id) {
                    p.picture = Some(art);
                }
                self.tell();
            }
        }
    }

    fn tell(&self) {
        if let Some(room) = &self.room {
            post(Event::Voice(Some(Box::new(room.clone()))));
        }
    }

    fn ask(&mut self, what: &str, args: Value, event: Option<&str>) {
        let mut m = json!({ "cmd": what, "args": args, "nonce": what });
        if let Some(e) = event {
            m["evt"] = e.into();
        }
        if let Some(pipe) = &mut self.pipe {
            let _ = pipe.send(1, &m);
        }
    }

    fn fetch(&self, id: String, path: String) {
        let (remote, side) = (self.remote.clone(), self.side);
        std::thread::spawn(move || {
            unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
            if let Ok(art) = web::get(PICTURES, &path).and_then(|b| picture(&b, side)) {
                remote.tell(Do::Picture(id, Arc::new(art)));
            }
        });
    }

    fn sign_in(&mut self, key: &Key) {
        self.ask("AUTHENTICATE", json!({ "access_token": key.access }), None);
    }

    fn message(&mut self, op: u32, m: Value) {
        if op == 2 {
            // Refused, such as when this app is not allowed for the account.
            self.close();
            self.failed(&format!("{} said no. Your account may not be a tester yet", name()));
            unsafe { WaitForSingleObject(HANDLE(self.remote.wake as _), AGAIN) };
            return;
        }
        if op == 3 {
            if let Some(pipe) = &mut self.pipe {
                let _ = pipe.send(4, &m);
            }
            return;
        }
        let d = &m["data"];
        let event = m["evt"].as_str().unwrap_or_default();
        let bad = event == "ERROR";
        match m["cmd"].as_str().unwrap_or_default() {
            "DISPATCH" if event == "READY" => {
                if self.asking {
                    let proof = secret();
                    let args = json!({
                        "client_id": APP, "scopes": SCOPES,
                        "code_challenge": challenge(&proof), "code_challenge_method": "S256",
                    });
                    self.renewed = false;
                    self.ask("AUTHORIZE", args, None);
                    PROOF.set(proof);
                } else if let Some(key) = Key::load() {
                    // Renewed a day early, so it never runs out in a call.
                    let key = if key.ends < super::ai::now() + 86_400 { key.renew().unwrap_or(key) } else { key };
                    self.sign_in(&key);
                }
            }
            "AUTHORIZE" if bad => self.failed("Permission was not given"),
            "AUTHORIZE" => {
                let code = d["code"].as_str().unwrap_or_default();
                match Key::from_code(code, &PROOF.take()) {
                    Some(key) if key.save().is_ok() => {
                        self.asking = false;
                        post(Event::Linked(None));
                        self.sign_in(&key);
                    }
                    _ => self.failed("Signing in did not work"),
                }
            }
            "AUTHENTICATE" if bad => match Key::load().filter(|_| !self.renewed).ok_or(true).and_then(|k| k.renew()) {
                Ok(key) => {
                    self.renewed = true;
                    self.sign_in(&key);
                }
                // Only a lost connection. The next sign-in tries again.
                Err(false) => {}
                Err(true) => {
                    let _ = std::fs::remove_file(Key::path());
                    self.close();
                    self.failed("Connect again to see who is talking");
                }
            },
            "AUTHENTICATE" => {
                self.me = d["user"]["id"].as_str().unwrap_or_default().into();
                self.ask("GET_VOICE_SETTINGS", json!({}), None);
                self.ask("SUBSCRIBE", json!({}), Some("VOICE_SETTINGS_UPDATE"));
                self.ask("SUBSCRIBE", json!({}), Some("VOICE_CHANNEL_SELECT"));
                self.ask("GET_SELECTED_VOICE_CHANNEL", json!({}), None);
            }
            "SET_VOICE_SETTINGS" => {
                self.sent = self.sent.saturating_sub(1);
                self.refused = bad;
                if bad {
                    self.ask("GET_VOICE_SETTINGS", json!({}), None);
                } else {
                    self.switches(d);
                }
            }
            _ if bad => {}
            "GET_VOICE_SETTINGS" => self.switches(d),
            "GET_SELECTED_VOICE_CHANNEL" => self.enter(d),
            "GET_GUILD" => {
                let Some(room) = self.room.as_mut().filter(|r| d["id"].as_str() == Some(&r.server_id)) else { return };
                room.server = d["name"].as_str().unwrap_or_default().into();
                let (id, icon) = (room.server_id.clone(), d["icon_url"].as_str().and_then(icon_path));
                self.tell();
                if let Some(path) = icon {
                    self.fetch(id, path);
                }
            }
            "DISPATCH" => match event {
                "VOICE_SETTINGS_UPDATE" => self.switches(d),
                "VOICE_CHANNEL_SELECT" => {
                    if let Some(old) = &self.room {
                        let id = old.id.clone();
                        for e in LIVE {
                            self.ask("UNSUBSCRIBE", json!({ "channel_id": id }), Some(e));
                        }
                    }
                    self.leave();
                    if d["channel_id"].is_string() {
                        self.ask("GET_SELECTED_VOICE_CHANNEL", json!({}), None);
                    }
                }
                "VOICE_STATE_CREATE" | "VOICE_STATE_UPDATE" => {
                    let Some(room) = &mut self.room else { return };
                    let wanted = room.state(d);
                    self.tell();
                    if let Some((id, path)) = wanted {
                        self.fetch(id, path);
                    }
                }
                _ => {
                    if self.room.as_mut().is_some_and(|r| r.live(event, d)) {
                        self.tell();
                    }
                }
            },
            _ => {}
        }
    }

    fn switches(&mut self, d: &Value) {
        if self.sent > 0 {
            // About a moment before the user's last press.
            return;
        }
        let old = self.set;
        self.set = (d["mute"].as_bool().unwrap_or(old.0), d["deaf"].as_bool().unwrap_or(old.1));
        self.show();
    }

    fn show(&mut self) {
        if let Some(room) = &mut self.room {
            (room.muted, room.deaf) = self.set;
            room.refused = self.refused;
            self.tell();
        }
    }

    fn enter(&mut self, d: &Value) {
        let Some(id) = d["id"].as_str() else { return self.leave() };
        let pid = self.pipe.as_ref().and_then(Pipe::owner);
        let path = pid.and_then(exe).unwrap_or_default();
        let mut room = Room {
            id: id.into(),
            server_id: d["guild_id"].as_str().unwrap_or_default().into(),
            name: d["name"].as_str().unwrap_or_default().into(),
            me: self.me.clone(),
            muted: self.set.0,
            deaf: self.set.1,
            since: super::ai::now(),
            pids: super::calls::running().into_iter().filter(|r| r.1 == path).map(|r| r.0).collect(),
            path,
            ..Default::default()
        };
        let people = d["voice_states"].as_array().into_iter().flatten();
        let wanted: Vec<_> = people.filter_map(|p| room.state(p)).collect();
        let server = room.server_id.clone();
        self.room = Some(room);
        self.tell();
        for e in LIVE {
            self.ask("SUBSCRIBE", json!({ "channel_id": id }), Some(e));
        }
        if !server.is_empty() {
            self.ask("GET_GUILD", json!({ "guild_id": server }), None);
        }
        for (id, path) in wanted {
            self.fetch(id, path);
        }
    }
}

thread_local!(static PROOF: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) });

/// Path of a server picture, if it is where pictures should be.
fn icon_path(url: &str) -> Option<String> {
    let path = url.strip_prefix("https://")?.strip_prefix(PICTURES)?.split('?').next()?;
    let name = path.strip_prefix("/icons/")?.rsplit_once('.')?.0;
    name.split('/').all(plain).then(|| format!("/icons/{name}.png?size=64"))
}

fn picture(bytes: &[u8], side: u32) -> Result<Art> {
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(bytes)?;
    writer.StoreAsync()?.join()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    decode(&RandomAccessStreamReference::CreateFromStream(&stream)?.into(), side)
}

/// The sign-in, kept encrypted for this account of this PC.
struct Key {
    access: String,
    renew: String,
    ends: i64,
}

/// The user connected the chat app.
pub fn linked() -> bool {
    Key::path().exists()
}

/// Ends the permission and removes what was kept.
pub fn forget() {
    if let Some(key) = Key::load() {
        let _ = web::send(HOST, "/api/oauth2/token/revoke", &[("client_id", APP), ("token", &key.access)]);
    }
    let _ = std::fs::remove_file(Key::path());
}

impl Key {
    fn path() -> PathBuf {
        crate::config::Config::path().with_file_name("voice.key")
    }

    fn read(answer: &[u8]) -> Option<Self> {
        let v: Value = serde_json::from_slice(answer).ok()?;
        Some(Self {
            access: v["access_token"].as_str()?.into(),
            renew: v["refresh_token"].as_str().unwrap_or_default().into(),
            ends: super::ai::now() + v["expires_in"].as_i64().unwrap_or(0),
        })
    }

    fn from_code(code: &str, proof: &str) -> Option<Self> {
        let form = [
            ("grant_type", "authorization_code"), ("client_id", APP), ("code", code),
            ("code_verifier", proof), ("redirect_uri", BACK),
        ];
        Self::read(&web::send(HOST, "/api/oauth2/token", &form).ok()?)
    }

    /// The error is true when the service itself said no.
    fn renew(&self) -> std::result::Result<Self, bool> {
        let form = [("grant_type", "refresh_token"), ("client_id", APP), ("refresh_token", &*self.renew)];
        let answer = web::send(HOST, "/api/oauth2/token", &form).map_err(|_| false)?;
        let key = Self::read(&answer).ok_or(true)?;
        key.save().map_err(|_| false)?;
        Ok(key)
    }

    fn save(&self) -> std::io::Result<()> {
        let text = json!([self.access, self.renew, self.ends]).to_string();
        std::fs::create_dir_all(Self::path().parent().unwrap())?;
        std::fs::write(Self::path(), sealed(text.as_bytes(), true)?)
    }

    fn load() -> Option<Self> {
        let text = sealed(&std::fs::read(Self::path()).ok()?, false).ok()?;
        let v: Value = serde_json::from_slice(&text).ok()?;
        Some(Self { access: v[0].as_str()?.into(), renew: v[1].as_str()?.into(), ends: v[2].as_i64()? })
    }
}

/// Encrypts or decrypts with the key Windows keeps for the user.
fn sealed(data: &[u8], lock: bool) -> Result<Vec<u8>> {
    let from = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as _ };
    let mut to = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if lock {
            CryptProtectData(&from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to)?;
        } else {
            CryptUnprotectData(&from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to)?;
        }
        let out = std::slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(to.pbData as _)));
        Ok(out)
    }
}

/// Random word that proves the code was asked for here.
fn secret() -> String {
    let mut bytes = [0u8; 48];
    let _ = unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    base64(&bytes)
}

fn challenge(proof: &str) -> String {
    let mut hash = [0u8; 32];
    let _ = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, proof.as_bytes(), &mut hash) };
    base64(&hash)
}

/// The kind that is safe in addresses, without padding.
fn base64(bytes: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for part in bytes.chunks(3) {
        let n = part.iter().fold(0u32, |n, b| n << 8 | *b as u32) << (8 * (3 - part.len()));
        for i in 0..=part.len() {
            out.push(SIGNS[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

/// The chat app's local pipe. Reads wait together with wishes from the
/// island, so nothing here has to look again and again.
struct Pipe {
    file: HANDLE,
    over: Box<OVERLAPPED>,
    part: Box<[u8; 16384]>,
    reading: bool,
    got: Vec<u8>,
    sent: HANDLE,
}

impl Pipe {
    fn open() -> Result<Self> {
        for i in 0..10 {
            let name = HSTRING::from(format!(r"\\.\pipe\discord-ipc-{i}"));
            let file = unsafe {
                CreateFileW(
                    &name, (GENERIC_READ | GENERIC_WRITE).0, FILE_SHARE_NONE, None, OPEN_EXISTING,
                    // The other side must not act in the user's name.
                    FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION, None,
                )
            };
            if let Ok(file) = file {
                let event = || unsafe { CreateEventW(None, true, false, None) };
                let over = Box::new(OVERLAPPED { hEvent: event()?, ..Default::default() });
                return Ok(Self { file, over, part: Box::new([0; 16384]), reading: false, got: vec![], sent: event()? });
            }
        }
        Err(Error::from(ERROR_FILE_NOT_FOUND))
    }

    /// Process that owns the other end.
    fn owner(&self) -> Option<u32> {
        let mut pid = 0;
        unsafe { GetNamedPipeServerProcessId(self.file, &mut pid) }.ok()?;
        Some(pid)
    }

    fn send(&mut self, op: u32, m: &Value) -> Result<()> {
        let text = m.to_string();
        let mut raw = op.to_le_bytes().to_vec();
        raw.extend((text.len() as u32).to_le_bytes());
        raw.extend(text.as_bytes());
        let mut over = OVERLAPPED { hEvent: self.sent, ..Default::default() };
        unsafe {
            match WriteFile(self.file, Some(&raw), None, Some(&mut over)) {
                Err(e) if e.code() != ERROR_IO_PENDING.to_hresult() => return Err(e),
                _ => {}
            }
            let mut n = 0;
            GetOverlappedResult(self.file, &over, &mut n, true)
        }
    }

    /// Sleeps until messages arrive or `wake` is set.
    fn wait(&mut self, wake: HANDLE) -> Result<Vec<(u32, Value)>> {
        unsafe {
            if !self.reading {
                match ReadFile(self.file, Some(&mut self.part[..]), None, Some(&mut *self.over)) {
                    Err(e) if e.code() != ERROR_IO_PENDING.to_hresult() => return Err(e),
                    _ => self.reading = true,
                }
            }
            if WaitForMultipleObjects(&[self.over.hEvent, wake], false, INFINITE) != WAIT_OBJECT_0 {
                return Ok(vec![]);
            }
            self.reading = false;
            let mut n = 0;
            GetOverlappedResult(self.file, &*self.over, &mut n, false)?;
            self.got.extend_from_slice(&self.part[..n as usize]);
        }
        frames(&mut self.got).ok_or(Error::from(ERROR_INVALID_DATA))
    }
}

impl Drop for Pipe {
    fn drop(&mut self) {
        unsafe {
            if self.reading {
                // Windows must be done with the buffer before it goes.
                let _ = CancelIoEx(self.file, Some(&*self.over));
                let _ = GetOverlappedResult(self.file, &*self.over, &mut 0, true);
            }
            for h in [self.file, self.over.hEvent, self.sent] {
                let _ = CloseHandle(h);
            }
        }
    }
}

/// Takes whole messages off the front. `None` if this cannot be the chat app.
fn frames(got: &mut Vec<u8>) -> Option<Vec<(u32, Value)>> {
    let mut out = vec![];
    while got.len() >= 8 {
        let word = |i: usize| u32::from_le_bytes(got[i..i + 4].try_into().unwrap());
        let (op, size) = (word(0), word(4) as usize);
        if size > 4 << 20 {
            return None;
        }
        if got.len() < 8 + size {
            break;
        }
        out.push((op, serde_json::from_slice(&got[8..8 + size]).ok()?));
        got.drain(..8 + size);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mute_and_deafen_work_as_in_the_chat_app() {
        assert_eq!(press((false, false), false), (true, false));
        assert_eq!(press((true, false), false), (false, false));
        assert_eq!(press((false, false), true), (false, true));
        // Hearing again leaves the microphone as it was.
        assert_eq!(press((true, true), true), (true, false));
        // Speaking again also means hearing again, muted before or not.
        assert_eq!(press((true, true), false), (false, false));
        assert_eq!(press((false, true), false), (false, false));
        assert!(is(&format!(r"C:\x\{}PTB.exe", name())) && !is(r"C:\x\other.exe"));
    }

    fn someone(id: &str, muted: bool) -> Value {
        json!({ "nick": "Sam", "user": { "id": id, "username": "sam1", "avatar": "ab12" },
                "voice_state": { "mute": false, "self_mute": muted, "deaf": false, "self_deaf": false } })
    }

    #[test]
    fn follows_people_and_talking() {
        let mut r = Room::default();
        assert_eq!(r.state(&someone("7", false)), Some(("7".into(), "/avatars/7/ab12.png?size=64".into())));
        // Known already, so the picture is not fetched again.
        assert_eq!(r.state(&someone("7", false)), None);
        assert!(r.live("SPEAKING_START", &json!({ "user_id": "7" })));
        assert!(!r.live("SPEAKING_START", &json!({ "user_id": "7" })));
        assert!(!r.live("SPEAKING_START", &json!({ "user_id": "stranger" })));
        assert!(r.people[0].talking);
        r.state(&someone("7", true));
        assert!(r.people[0].muted && !r.people[0].talking);
        assert!(r.live("VOICE_STATE_DELETE", &json!({ "user": { "id": "7" } })));
        assert!(r.people.is_empty());
    }

    #[test]
    fn odd_ids_never_reach_an_address() {
        let mut r = Room::default();
        assert_eq!(r.state(&someone("../x", false)), None);
        assert_eq!(icon_path("https://cdn.discordapp.com/icons/12/a_9.webp?size=128").as_deref(), Some("/icons/12/a_9.png?size=64"));
        assert_eq!(icon_path("https://elsewhere.example/icons/12/a.png"), None);
        assert_eq!(icon_path("https://cdn.discordapp.com/icons/../a.png"), None);
    }

    #[test]
    fn messages_may_arrive_in_pieces() {
        let mut raw = vec![1, 0, 0, 0, 7, 0, 0, 0];
        raw.extend(b"{\"a\":1}");
        let whole = raw.clone();
        raw.extend(&whole[..10]);
        assert_eq!(frames(&mut raw), Some(vec![(1, json!({ "a": 1 }))]));
        raw.extend(&whole[10..]);
        assert_eq!(frames(&mut raw), Some(vec![(1, json!({ "a": 1 }))]));
        assert!(raw.is_empty());
        assert_eq!(frames(&mut vec![0xff; 12]), None);
    }

    #[test]
    fn proof_matches_the_standard_example() {
        // From RFC 7636, appendix B.
        assert_eq!(challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_ne!(secret(), secret());
        assert_eq!(secret().len(), 64);
    }

    #[test]
    fn sign_in_is_sealed() {
        let locked = sealed(b"token", true).unwrap();
        assert!(!locked.windows(5).any(|w| w == b"token"));
        assert_eq!(sealed(&locked, false).unwrap(), b"token");
    }
}
