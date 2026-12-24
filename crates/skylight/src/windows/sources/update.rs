//! Newer versions of this app, from its releases on GitHub. Only looks; what is
//! found is downloaded and installed after a click.

use super::web::{fetch, moved};
use super::{post, Event};
use crate::autostart;
use crate::config::Config;
use std::io::{Error, Read, Result, Write};
use std::path::{Path, PathBuf};
use std::{fmt, fs};
use windows::core::{w, Owned};
use windows::Win32::Security::Cryptography::*;
use windows::Win32::System::Registry::*;

const HOST: &str = "github.com";
/// Where people get it themselves.
pub const PAGE: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest");
const SETUP: &str = "SkylightSetup.exe";
const SUMS: &str = "SHA256SUMS.txt";
/// Far more than the real files need.
const MOST: usize = 64 << 20;
const MOST_SUMS: usize = 16 << 10;
/// An available version is mentioned again after this long, in seconds.
const DAY: i64 = 24 * 3600;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version([u32; 3]);

impl Version {
    /// Reads `1.2.3` or `v1.2.3`. Anything else, such as a test version, is
    /// not for everyone.
    fn read(text: &str) -> Option<Self> {
        let mut parts = text.strip_prefix('v').unwrap_or(text).split('.').map(|p| {
            p.bytes().all(|b| b.is_ascii_digit()).then(|| p.parse().ok()).flatten()
        });
        let all = [parts.next()??, parts.next()??, parts.next()??];
        parts.next().is_none().then_some(Self(all))
    }

    pub fn own() -> Self {
        Self::read(env!("CARGO_PKG_VERSION")).unwrap_or(Self([0; 3]))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let [a, b, c] = self.0;
        write!(f, "{a}.{b}.{c}")
    }
}

pub enum News {
    /// The newest version there is, or nothing when that could not be told.
    Newest(Option<Version>),
    /// The new version was not installed. This one still runs.
    Failed,
}

/// What is known about a newer version.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Unknown,
    /// The user asked, and GitHub has not answered.
    Asking,
    Unreachable,
    Current,
    Found(Version),
    Loading(Version),
    Failed(Version),
}

impl State {
    /// The version the user can still get.
    pub fn offers(self) -> Option<Version> {
        match self {
            Self::Found(v) | Self::Failed(v) => Some(v),
            _ => None,
        }
    }

    /// What follows from an answer.
    pub fn hear(self, newest: Option<Version>, own: Version) -> Self {
        match (self, newest) {
            (Self::Loading(_), _) => self,
            (Self::Asking, None) => Self::Unreachable,
            (_, None) => self,
            // Trying the same one again would go wrong again.
            (Self::Failed(old), Some(new)) if old == new => self,
            (_, Some(new)) if new > own => Self::Found(new),
            _ => Self::Current,
        }
    }
}

/// Asks for the newest version.
pub fn look() {
    std::thread::spawn(|| post(Event::Update(News::Newest(newest()))));
}

fn newest() -> Option<Version> {
    // The page of the newest release is a redirect that names its version.
    // GitHub's API would tell too, but answers only so often per network.
    tagged(&moved(HOST, &path("/latest")).ok()?)
}

fn path(rest: &str) -> String {
    let own = env!("CARGO_PKG_REPOSITORY").trim_start_matches("https://github.com");
    format!("{own}/releases{rest}")
}

/// The version in the address of a release.
fn tagged(address: &str) -> Option<Version> {
    Version::read(address.split_once("/releases/tag/")?.1)
}

/// Downloads and installs `version`. The setup closes this program and opens
/// the new one, so only a failure is ever told.
pub fn install(version: Version) {
    std::thread::spawn(move || {
        let done = download(version, &folder()).and_then(|setup| run(&setup));
        if done.is_err() {
            clean();
            post(Event::Update(News::Failed));
        }
    });
}

/// False for a copy that no setup put there, such as one just built.
pub fn installed() -> bool {
    let place = home();
    std::env::current_exe().is_ok_and(|exe| exe.parent().is_some_and(|at| same(at, &place)))
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Skylight")
}

fn same(a: &Path, b: &Path) -> bool {
    let plain = |p: &Path| p.to_string_lossy().trim_end_matches('\\').to_lowercase();
    plain(a) == plain(b)
}

fn folder() -> PathBuf {
    std::env::temp_dir().join("skylight-update")
}

/// Removes what an earlier update left behind.
pub fn clean() {
    let _ = fs::remove_dir_all(folder());
}

/// Puts the setup of `version` into the new folder `to`, if it is the file that
/// the release lists.
fn download(version: Version, to: &Path) -> Result<PathBuf> {
    let from = |name: &str| path(&format!("/download/v{version}/{name}"));
    let mut sums = vec![];
    fetch(HOST, &from(SUMS), MOST_SUMS, &mut |part| Ok(sums.extend_from_slice(part)))?;
    let wanted = listed(&String::from_utf8_lossy(&sums), SETUP).ok_or_else(|| Error::other("not listed"))?;
    let _ = fs::remove_dir_all(to);
    // Fails if something is in the way, so nothing else can be in there.
    fs::create_dir(to)?;
    let setup = to.join(SETUP);
    let mut file = fs::File::create_new(&setup)?;
    fetch(HOST, &from(SETUP), MOST, &mut |part| file.write_all(part))?;
    file.sync_all()?;
    drop(file);
    if sum(&setup)? != wanted {
        return Err(Error::other("not the file that was released"));
    }
    Ok(setup)
}

/// The checksum of `name` in a list as `sha256sum` writes it.
fn listed(sums: &str, name: &str) -> Option<String> {
    let mut lines = sums.lines().filter_map(|l| l.split_once(char::is_whitespace));
    let (sum, _) = lines.find(|(_, file)| file.trim_start().trim_start_matches('*').trim_end() == name)?;
    (sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit())).then(|| sum.to_lowercase())
}

fn sum(file: &Path) -> Result<String> {
    let mut file = fs::File::open(file)?;
    let mut part = vec![0u8; 64 << 10];
    let mut out = [0u8; 32];
    unsafe {
        let mut hash = Owned::new(BCRYPT_HASH_HANDLE::default());
        BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut *hash, None, None, 0).ok()?;
        loop {
            let read = file.read(&mut part)?;
            if read == 0 {
                break;
            }
            BCryptHashData(*hash, &part[..read], 0).ok()?;
        }
        BCryptFinishHash(*hash, &mut out, 0).ok()?;
    }
    Ok(out.iter().map(|b| format!("{b:02x}")).collect())
}

/// Runs the setup without its window. It ends this program, so coming back from
/// here means that it did not get that far.
fn run(setup: &Path) -> Result<()> {
    let tasks = tasks(autostart::enabled(), in_path(&user_path(), &home()));
    let status = std::process::Command::new(setup)
        .args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", &format!("/TASKS={tasks}")])
        .status()?;
    Err(Error::other(format!("the setup ended with {status}")))
}

/// What the user has now, so an update changes neither. The setup would
/// otherwise go by what was ticked when it last ran, if it ever did.
fn tasks(startup: bool, path: bool) -> String {
    let all = [("startup", startup), ("path", path)];
    all.iter().filter(|t| t.1).map(|t| t.0).collect::<Vec<_>>().join(",")
}

fn in_path(all: &str, folder: &Path) -> bool {
    all.split(';').any(|p| same(Path::new(p), folder))
}

/// The user's own part of PATH, as it is now rather than when we started.
fn user_path() -> String {
    let mut size = 0u32;
    let read = |to: Option<*mut core::ffi::c_void>, size: &mut u32| unsafe {
        RegGetValueW(HKEY_CURRENT_USER, w!("Environment"), w!("Path"), RRF_RT_REG_SZ, None, to, Some(size)).is_ok()
    };
    if !read(None, &mut size) {
        return String::new();
    }
    let mut text = vec![0u16; size as usize / 2 + 1];
    size = text.len() as u32 * 2;
    if !read(Some(text.as_mut_ptr().cast()), &mut size) {
        return String::new();
    }
    let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..end])
}

/// Which version was last mentioned, and when. Beside the settings, so
/// starting again does not mention it again.
fn note() -> PathBuf {
    Config::path().with_file_name("update.txt")
}

pub fn told(version: Version, now: i64) {
    let _ = fs::write(note(), format!("{version} {now}\n"));
}

/// True when it is time to mention `version`.
pub fn due(version: Version, now: i64) -> bool {
    fs::read_to_string(note()).map_or(true, |text| again(&text, version, now))
}

fn again(note: &str, version: Version, now: i64) -> bool {
    let last = note.trim().split_once(' ').and_then(|(v, at)| Some((Version::read(v)?, at.parse::<i64>().ok()?)));
    // A clock that was set back must not silence it.
    last.is_none_or(|(v, at)| v != version || !(0..DAY).contains(&(now - at)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Version {
        Version::read(text).unwrap()
    }

    #[test]
    fn versions_compare_by_number() {
        assert!(v("0.10.0") > v("0.9.9") && v("1.0.0") > v("0.99.0") && v("v0.8.2") == v("0.8.2"));
        assert_eq!(v("v1.20.3").to_string(), "1.20.3");
        for odd in ["", "1.2", "1.2.3.4", "1.2.3-beta", "v1.2.x", "+1.2.3", "1..3", "99999999999.0.0"] {
            assert_eq!(Version::read(odd), None, "{odd}");
        }
        assert_ne!(Version::own(), Version([0; 3]));
    }

    #[test]
    fn a_release_is_known_by_its_address() {
        assert_eq!(tagged("https://github.com/COPPSARY/skylight/releases/tag/v0.8.2"), Some(v("0.8.2")));
        for odd in ["https://github.com/login", "https://github.com/COPPSARY/skylight/releases", ""] {
            assert_eq!(tagged(odd), None);
        }
        assert_eq!(path("/latest"), "/COPPSARY/skylight/releases/latest");
    }

    #[test]
    fn only_something_newer_is_offered() {
        let own = v("0.9.0");
        assert_eq!(State::Unknown.hear(Some(v("0.9.1")), own), State::Found(v("0.9.1")));
        assert_eq!(State::Unknown.hear(Some(own), own), State::Current);
        assert_eq!(State::Unknown.hear(Some(v("0.8.2")), own), State::Current);
        // Without an answer only someone who asked hears about it.
        assert_eq!(State::Unknown.hear(None, own), State::Unknown);
        assert_eq!(State::Asking.hear(None, own), State::Unreachable);
        assert_eq!(State::Found(v("0.9.1")).hear(None, own), State::Found(v("0.9.1")));
        // Nothing gets in the way of an update, or repeats a failed one.
        assert_eq!(State::Loading(v("0.9.1")).hear(Some(v("0.9.2")), own), State::Loading(v("0.9.1")));
        assert_eq!(State::Failed(v("0.9.1")).hear(Some(v("0.9.1")), own), State::Failed(v("0.9.1")));
        assert_eq!(State::Failed(v("0.9.1")).hear(Some(v("0.9.2")), own), State::Found(v("0.9.2")));
    }

    #[test]
    fn a_version_is_mentioned_once_a_day() {
        let new = v("0.9.1");
        assert!(again("", new, 5) && again("junk", new, 5));
        assert!(!again("0.9.1 1000\n", new, 1000 + DAY - 1) && again("0.9.1 1000\n", new, 1000 + DAY));
        assert!(again("0.9.0 1000\n", new, 1001) && again("0.9.1 1000\n", new, 10));
    }

    #[test]
    fn finds_the_checksum_of_the_setup_only() {
        let (a, b) = ("AB".repeat(32), "cd".repeat(32));
        let sums = format!("{b}  skylight.zip\n{a}  SkylightSetup.exe\n{b} *other.exe\n");
        assert_eq!(listed(&sums, SETUP), Some(a.to_lowercase()));
        assert_eq!(listed(&sums, "other.exe"), Some(b.clone()));
        for odd in [String::new(), "abc  SkylightSetup.exe".into(), format!("{b}  my-SkylightSetup.exe"), "<html>".into()] {
            assert_eq!(listed(&odd, SETUP), None, "{odd}");
        }
    }

    #[test]
    fn checksums_are_those_of_sha256sum() {
        let file = std::env::temp_dir().join(format!("skylight-test-sum-{}", std::process::id()));
        fs::write(&file, "abc").unwrap();
        assert_eq!(sum(&file).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        fs::write(&file, "abd").unwrap();
        assert_ne!(sum(&file).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        fs::remove_file(&file).unwrap();
    }

    #[test]
    fn the_users_choices_are_kept() {
        assert_eq!([tasks(true, true), tasks(false, true), tasks(false, false)], ["startup,path", "path", ""]);
        let at = Path::new(r"C:\Users\a\AppData\Local\Skylight");
        assert!(in_path(r"C:\x;c:\users\a\appdata\local\skylight\;D:\y", at));
        assert!(!in_path(r"C:\x;C:\Users\a\AppData\Local\Skylight2", at) && !in_path("", at));
    }

    /// Needs the network: `cargo test -p skylight -- --ignored released`.
    #[test]
    #[ignore]
    fn the_released_setup_can_be_downloaded() {
        let to = std::env::temp_dir().join(format!("skylight-test-update-{}", std::process::id()));
        let version = newest().unwrap();
        let setup = download(version, &to).unwrap();
        assert!(fs::read(&setup).unwrap().starts_with(b"MZ"));
        // One that was never released leaves nothing to run.
        fs::remove_dir_all(&to).unwrap();
        assert!(download(v("0.0.1"), &to).is_err() && !to.exists());
    }
}
