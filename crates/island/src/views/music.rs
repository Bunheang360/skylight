//! Now playing: artwork and waveform when compact, full controls when open.

use super::parts::{icon, Bars, Cover, Slider, BARS};
use super::{left, Activity, Form, Pointer, EXPANDED_WIDTH as W, PILL};
use crate::launch;
use crate::render::icons;
use crate::render::text::{style, Align};
use crate::shape::Shape;
use crate::sources::levels::BANDS;
use crate::sources::lyrics::{current, Line};
use crate::sources::media::{Command, Track};
use crate::sources::volume::{Output, Volume};
use crate::ui::{Layer, Ui};
use std::sync::mpsc::Sender;
use std::time::Duration;
use windows::core::Result;

const PAD: f32 = 22.0;
const COVER: f32 = 60.0;
const TIME_Y: f32 = 104.0;
const SEEK: (f32, f32) = (W - PAD * 2.0 - 96.0, 6.0);
const SEEK_X: f32 = PAD + 48.0;
const CONTROLS_Y: f32 = 144.0;
const VOLUME_Y: f32 = 184.0;
const LOUD: (f32, f32) = (W - PAD * 2.0 - 76.0, 6.0);
const LOUD_X: f32 = PAD + 34.0;
const OUTPUT_X: f32 = W - PAD - 11.0;
const LYRICS_Y: f32 = 206.0;
const LYRICS_H: f32 = 56.0;
const ROW: f32 = 38.0;
const LIST_Y: f32 = 94.0;
const MAX_ROWS: usize = 5;

#[derive(Clone, Copy, PartialEq)]
enum Grab {
    Seek,
    Volume,
}

pub struct Music {
    track: Track,
    send: Sender<Command>,
    volume: Option<Volume>,
    form: Form,
    lines: Vec<Line>,
    line: Option<usize>,
    /// Output picker, open while not empty.
    outputs: Vec<Output>,
    grab: Option<(Grab, f32)>,
    cover: Cover,
    bars: Bars,
    header: Layer,
    time: Layer,
    seek: Slider,
    controls: Layer,
    loud: Slider,
    loud_icons: Layer,
    lyrics: Layer,
    list: Layer,
    bubble: Layer,
}

impl Music {
    pub fn new(ui: &Ui, main: &Shape, bubble: &Shape, track: Track, send: Sender<Command>) -> Result<Self> {
        let me = Self {
            cover: Cover::new(ui)?,
            bars: Bars::new(ui)?,
            header: ui.layer((W - PAD * 2.0 - COVER - 14.0 - 34.0, 48.0), |_| Ok(()))?,
            time: ui.layer((W - PAD * 2.0, 18.0), |_| Ok(()))?,
            seek: Slider::new(ui, SEEK)?,
            controls: ui.layer((W, 48.0), |_| Ok(()))?,
            loud: Slider::new(ui, LOUD)?,
            loud_icons: ui.layer((W, 30.0), |c| {
                icon(c, &icons::SPEAKER, (PAD + 11.0, 15.0), 22.0, 0.65)?;
                icon(c, &icons::HEADPHONES, (OUTPUT_X, 15.0), 24.0, 0.85)
            })?,
            lyrics: ui.layer((W - PAD * 2.0, LYRICS_H), |_| Ok(()))?,
            list: ui.layer((W, ROW * MAX_ROWS as f32), |_| Ok(()))?,
            bubble: ui.layer((PILL, PILL), |_| Ok(()))?,
            track, send,
            volume: Volume::new().ok(),
            form: Form::Hidden,
            lines: vec![],
            line: None,
            outputs: vec![],
            grab: None,
        };
        let x = left(W);
        let put = main.content.Children()?;
        for (layer, at) in [
            (&me.header, (PAD + COVER + 14.0, 26.0)),
            (&me.time, (PAD, TIME_Y - 9.0)),
            (&me.controls, (0.0, CONTROLS_Y - 24.0)),
            (&me.loud_icons, (0.0, VOLUME_Y - 15.0)),
            (&me.lyrics, (PAD, LYRICS_Y)),
            (&me.list, (0.0, LIST_Y)),
        ] {
            layer.visual.SetOffset(ui.v3((x + at.0, at.1)))?;
            put.InsertAtTop(&layer.visual)?;
        }
        me.seek.root.SetOffset(ui.v3((x + SEEK_X, TIME_Y - 3.0)))?;
        me.loud.root.SetOffset(ui.v3((x + LOUD_X, VOLUME_Y - 3.0)))?;
        for slider in [&me.seek, &me.loud] {
            slider.root.SetOpacity(0.0)?;
            put.InsertAtTop(&slider.root)?;
        }
        put.InsertAtTop(&me.cover.visual)?;
        put.InsertAtTop(&me.bars.root)?;
        bubble.pinned.Children()?.InsertAtTop(&me.bubble.visual)?;
        me.draw_song(ui)?;
        me.draw_controls(ui)?;
        Ok(me)
    }

    pub fn track(&self) -> &Track {
        &self.track
    }

    pub fn update(&mut self, ui: &Ui, track: Track) -> Result<()> {
        let art = |t: &Track| t.art.as_ref().map(std::sync::Arc::as_ptr);
        let new_song = !self.track.same_song(&track);
        let redraw = new_song || art(&self.track) != art(&track);
        let toggled = self.track.playing != track.playing;
        self.track = track;
        if new_song {
            self.lines.clear();
            self.line = None;
            self.draw_lyrics(ui)?;
        }
        if redraw {
            self.draw_song(ui)?;
            if new_song && self.form == Form::Expanded {
                self.header.pulse(ui)?;
            }
        }
        if toggled {
            self.draw_controls(ui)?;
            self.place_cover(ui)?;
        }
        if !self.track.playing {
            self.bars.set(ui, &[0.0; BANDS])?;
        }
        self.run_seek(ui)?;
        self.tick(ui)
    }

    pub fn levels(&self, ui: &Ui, levels: &[f32; BANDS]) -> Result<()> {
        if self.track.playing && self.form != Form::Hidden { self.bars.set(ui, levels) } else { Ok(()) }
    }

    /// True while the waveform is on screen and has something to show.
    pub fn wants_levels(&self) -> bool {
        self.track.playing && self.form != Form::Hidden
    }

    pub fn set_lyrics(&mut self, ui: &Ui, lines: Vec<Line>) -> Result<()> {
        self.lines = lines;
        self.line = None;
        self.sync_lyrics(ui)?;
        self.arrange(ui, self.form)
    }

    pub fn volume_changed(&self, ui: &Ui) -> Result<()> {
        match &self.volume {
            Some(v) if !matches!(self.grab, Some((Grab::Volume, _))) => self.loud.set(ui, v.get()),
            _ => Ok(()),
        }
    }

    /// Redraws the clock and returns when to call again, if it is running.
    pub fn tick(&mut self, ui: &Ui) -> Result<()> {
        if self.form != Form::Expanded || !self.outputs.is_empty() {
            return Ok(());
        }
        let now = match self.grab {
            Some((Grab::Seek, part)) => part as f64 * self.track.length,
            _ => self.track.position(),
        };
        let length = self.track.length;
        self.time.redraw(ui, |c| {
            let small = |align| style(12.0, 550.0, align);
            let (w, dim) = (W - PAD * 2.0, c.white(0.55)?);
            c.text.draw(c.dc, &clock(now), small(Align::Left), (0.0, 0.0, 46.0, 18.0), &dim)?;
            if length > 0.0 {
                let rest = format!("-{}", clock(length - now));
                c.text.draw(c.dc, &rest, small(Align::Right), (w - 46.0, 0.0, 46.0, 18.0), &dim)?;
            }
            Ok(())
        })?;
        self.sync_lyrics(ui)
    }

    /// Time until the clock or the lyric line changes next.
    pub fn next_tick(&self) -> Option<Duration> {
        if self.form != Form::Expanded || !self.track.playing || !self.outputs.is_empty() {
            return None;
        }
        let now = self.track.position();
        let second = 1.0 - now.fract();
        let line = self.lines.iter().map(|l| l.at - now).find(|d| *d > 0.0).unwrap_or(second);
        Some(Duration::from_secs_f64(second.min(line).max(0.02) + 0.005))
    }

    fn has_lyrics(&self) -> bool {
        !self.lines.is_empty()
    }

    fn sync_lyrics(&mut self, ui: &Ui) -> Result<()> {
        // Slightly early, because the change itself takes a moment.
        let line = current(&self.lines, self.track.position() + 0.15);
        if line != self.line {
            self.line = line;
            self.draw_lyrics(ui)?;
            if self.form == Form::Expanded && self.outputs.is_empty() {
                self.lyrics.pulse(ui)?;
            }
        }
        Ok(())
    }

    fn draw_lyrics(&self, ui: &Ui) -> Result<()> {
        let text = |i: usize| self.lines.get(i).map_or("", |l| l.text.as_str());
        let at = self.line.map_or(0, |i| i + 1);
        let now = self.line.map_or("\u{2022} \u{2022} \u{2022}", text);
        let accent = self.track.art.as_ref().map_or((1.0, 1.0, 1.0), |a| a.accent);
        self.lyrics.redraw(ui, |c| {
            if !self.lines.is_empty() {
                let w = W - PAD * 2.0;
                let line = |size, weight| style(size, weight, Align::Center);
                let (big, small) = (line(16.0, 680.0), line(14.0, 560.0));
                c.text.draw(c.dc, now, c.text.fit(now, big, w)?, (0.0, 2.0, w, 24.0), &c.color(accent, 1.0)?)?;
                c.text.draw(c.dc, text(at), c.text.fit(text(at), small, w)?, (0.0, 27.0, w, 22.0), &c.white(0.38)?)?;
            }
            Ok(())
        })
    }

    fn draw_song(&self, ui: &Ui) -> Result<()> {
        let art = self.track.art.as_deref();
        self.cover.paint(ui, art)?;
        self.bars.tint(ui, art.map_or((1.0, 1.0, 1.0), |a| a.accent))?;
        let w = W - PAD * 2.0 - COVER - 14.0 - 34.0;
        self.header.redraw(ui, |c| {
            let t = &self.track;
            c.text.draw(c.dc, &t.title, style(17.0, 620.0, Align::Left), (0.0, 0.0, w, 25.0), &c.white(1.0)?)?;
            c.text.draw(c.dc, &t.artist, style(15.0, 450.0, Align::Left), (0.0, 25.0, w, 22.0), &c.white(0.6)?)
        })?;
        self.bubble.redraw(ui, |c| match art {
            Some(art) => ui.gpu.circle(c.dc, &art.pixels, art.side, (PILL / 2.0, PILL / 2.0), 12.0),
            None => icon(c, &icons::NOTE, (PILL / 2.0, PILL / 2.0), 20.0, 0.9),
        })
    }

    fn draw_controls(&self, ui: &Ui) -> Result<()> {
        let play = if self.track.playing { &icons::PAUSE } else { &icons::PLAY };
        self.controls.redraw(ui, |c| {
            icon(c, &icons::PREVIOUS, (W / 2.0 - 76.0, 24.0), 32.0, 1.0)?;
            icon(c, play, (W / 2.0, 24.0), 40.0, 1.0)?;
            icon(c, &icons::NEXT, (W / 2.0 + 76.0, 24.0), 32.0, 1.0)
        })
    }

    fn draw_list(&self, ui: &Ui) -> Result<()> {
        self.list.redraw(ui, |c| {
            for (i, o) in self.outputs.iter().enumerate() {
                let middle = (i as f32 + 0.5) * ROW;
                let alpha = if o.current { 1.0 } else { 0.7 };
                icon(c, &icons::SPEAKER, (PAD + 11.0, middle), 20.0, alpha)?;
                let area = (PAD + 32.0, middle - 12.0, W - PAD * 2.0 - 64.0, 24.0);
                c.text.draw(c.dc, &o.name, style(15.0, 550.0, Align::Left), area, &c.white(alpha)?)?;
                if o.current {
                    icon(c, &icons::CHECK, (W - PAD - 10.0, middle), 18.0, 1.0)?;
                }
            }
            Ok(())
        })
    }

    fn run_seek(&self, ui: &Ui) -> Result<()> {
        let t = &self.track;
        if t.length <= 0.0 {
            return self.seek.set(ui, 0.0);
        }
        let (now, part) = (t.position(), (t.position() / t.length) as f32);
        if t.playing && self.form == Form::Expanded {
            self.seek.run(ui, part, t.length - now)
        } else {
            self.seek.set(ui, part)
        }
    }

    fn place_cover(&self, ui: &Ui) -> Result<()> {
        let (w, _) = self.size(self.form);
        let x = left(w);
        match self.form {
            Form::Expanded => {
                // Paused artwork steps back a little.
                let side = if self.track.playing { COVER } else { COVER - 8.0 };
                let inset = (COVER - side) / 2.0;
                self.cover.arrange(ui, (x + PAD + inset, 20.0 + inset), side, 13.0)?;
                ui.spring_v3(&self.bars.root, "Offset", ui.v3((x + W - PAD - BARS.0, 50.0 - BARS.1 / 2.0)))
            }
            _ => {
                let x = left(self.size(Form::Compact).0);
                let side = 24.0;
                let edge = (PILL - side) / 2.0;
                self.cover.arrange(ui, (x + edge + 1.0, edge), side, 6.5)?;
                let right = x + self.size(Form::Compact).0 - edge - 4.0 - BARS.0;
                ui.spring_v3(&self.bars.root, "Offset", ui.v3((right, (PILL - BARS.1) / 2.0)))
            }
        }
    }

    fn command(&self, command: Command) {
        let _ = self.send.send(command);
    }
}

impl Activity for Music {
    fn size(&self, form: Form) -> (f32, f32) {
        match form {
            Form::Expanded if !self.outputs.is_empty() => {
                (W, LIST_Y + ROW * self.outputs.len() as f32 + 14.0)
            }
            Form::Expanded => (W, LYRICS_Y + if self.has_lyrics() { LYRICS_H + 8.0 } else { 6.0 }),
            _ => (204.0, PILL),
        }
    }

    fn arrange(&mut self, ui: &Ui, form: Form) -> Result<()> {
        let opened = form == Form::Expanded && self.form != Form::Expanded;
        self.form = form;
        if form != Form::Expanded {
            self.outputs.clear();
            self.grab = None;
            if let Some(v) = &mut self.volume {
                v.close();
            }
        } else if opened {
            if let Some(v) = &mut self.volume {
                v.open();
                self.loud.set(ui, v.get())?;
            }
        }
        let open = form == Form::Expanded;
        let normal = open && self.outputs.is_empty();
        self.header.show(ui, open)?;
        for layer in [&self.time, &self.controls, &self.loud_icons] {
            layer.show(ui, normal)?;
        }
        self.lyrics.show(ui, normal && self.has_lyrics())?;
        self.list.show(ui, open && !normal)?;
        let fade = |on: bool| if on { (1.0, 280) } else { (0.0, 140) };
        for slider in [&self.seek, &self.loud] {
            let (to, time) = fade(normal);
            ui.ease(&slider.root, "Opacity", to, time)?;
        }
        let (to, time) = fade(form != Form::Hidden);
        ui.ease(&self.cover.visual, "Opacity", to, time)?;
        ui.ease(&self.bars.root, "Opacity", to, time)?;
        self.place_cover(ui)?;
        self.run_seek(ui)?;
        self.tick(ui)
    }

    fn bubble(&self) -> &Layer {
        &self.bubble
    }

    fn pointer(&mut self, ui: &Ui, what: Pointer, x: f32, y: f32) -> Result<bool> {
        let part = |from: f32, width: f32| ((x - from) / width).clamp(0.0, 1.0);
        if let Some((grab, _)) = self.grab {
            let at = if grab == Grab::Seek { part(SEEK_X, SEEK.0) } else { part(LOUD_X, LOUD.0) };
            if grab == Grab::Volume {
                self.loud.set(ui, at)?;
                if let Some(v) = &self.volume {
                    v.set(at);
                }
            } else {
                self.seek.set(ui, at)?;
            }
            self.grab = Some((grab, at));
            if what == Pointer::Up {
                self.grab = None;
                if grab == Grab::Seek {
                    let to = at as f64 * self.track.length;
                    self.track.moved_to(to);
                    self.command(Command::Seek(to));
                    self.run_seek(ui)?;
                }
            }
            self.tick(ui)?;
            return Ok(true);
        }
        if what != Pointer::Down {
            return Ok(false);
        }
        if !self.outputs.is_empty() {
            let row = ((y - LIST_Y) / ROW).floor();
            if row >= 0.0 && (row as usize) < self.outputs.len() {
                let picked = self.outputs.swap_remove(row as usize);
                if let Some(v) = &mut self.volume {
                    let _ = v.choose(&picked);
                }
            }
            self.outputs.clear();
            self.arrange(ui, Form::Expanded)?;
            self.volume_changed(ui)?;
            return Ok(true);
        }
        let near = |cx: f32, cy: f32, reach: f32| (x - cx).abs() <= reach && (y - cy).abs() <= reach;
        let on = |from: f32, width: f32, cy: f32| x >= from - 8.0 && x <= from + width + 8.0 && (y - cy).abs() <= 12.0;
        if near(W / 2.0, CONTROLS_Y, 24.0) {
            self.command(Command::Toggle);
        } else if near(W / 2.0 - 76.0, CONTROLS_Y, 24.0) {
            self.command(Command::Previous);
        } else if near(W / 2.0 + 76.0, CONTROLS_Y, 24.0) {
            self.command(Command::Next);
        } else if near(OUTPUT_X, VOLUME_Y, 18.0) {
            self.outputs = self.volume.as_ref().and_then(|v| v.outputs().ok()).unwrap_or_default();
            self.outputs.truncate(MAX_ROWS);
            self.draw_list(ui)?;
            self.arrange(ui, Form::Expanded)?;
        } else if on(SEEK_X, SEEK.0, TIME_Y) && self.track.seekable && self.track.length > 0.0 {
            self.grab = Some((Grab::Seek, 0.0));
            return self.pointer(ui, Pointer::Move, x, y);
        } else if on(LOUD_X, LOUD.0, VOLUME_Y) {
            self.grab = Some((Grab::Volume, 0.0));
            return self.pointer(ui, Pointer::Move, x, y);
        } else {
            return Ok(false);
        }
        Ok(true)
    }

    fn open(&self) {
        launch::focus(&self.track.app);
    }
}

fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::clock;

    #[test]
    fn clock_reads_naturally() {
        assert_eq!(clock(-3.0), "0:00");
        assert_eq!(clock(65.9), "1:05");
        assert_eq!(clock(3725.0), "1:02:05");
    }
}
