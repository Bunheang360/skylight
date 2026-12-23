//! Connecting the voice chat app: how it is going, what the user is told and
//! the one thing to do next. The island and the settings both ask here, so
//! they always say the same.

use crate::sources::voice::{self, Trouble};
use crate::views::menu::Pick;

/// Steps to an app of one's own, for those the built-in one does not let in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Make,
    Copy,
    Allow,
    Approve,
}

impl Step {
    pub const ALL: [Self; 4] = [Self::Make, Self::Copy, Self::Allow, Self::Approve];

    pub fn number(self) -> usize {
        self as usize + 1
    }

    pub fn before(self) -> Option<Self> {
        (self as usize).checked_sub(1).map(|i| Self::ALL[i])
    }
}

/// How connecting is going.
#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    Offer,
    /// The question is on the screen of the chat app.
    Waiting,
    Trouble(Trouble),
    On,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Button {
    pub text: String,
    /// The thing to do now, rather than something quiet.
    pub main: bool,
    pub pick: Pick,
}

fn button(text: impl Into<String>, main: bool, pick: Pick) -> Button {
    Button { text: text.into(), main, pick }
}

impl Trouble {
    /// The step that puts it right. None if trying again is enough.
    pub fn step(&self) -> Option<Step> {
        match self {
            Self::NotLetIn => Some(Step::Make),
            Self::WrongId => Some(Step::Copy),
            Self::Redirect | Self::NotPublic => Some(Step::Allow),
            _ => None,
        }
    }

    /// In a few words, for the island.
    fn short(&self) -> String {
        let chat = voice::name();
        match self {
            Self::NotOpen => format!("Open the {chat} app first"),
            Self::NotLetIn => format!("{chat} needs a one-time setup"),
            Self::Cancelled => "You cancelled it".into(),
            Self::Offline => "No internet connection".into(),
            Self::WrongId => "That ID did not work".into(),
            Self::Redirect | Self::NotPublic => "One setting is missing".into(),
            Self::Expired => format!("{chat} signed you out"),
            Self::Other(said) => format!("{chat}: {said}"),
        }
    }

    /// Above the step that puts it right.
    pub fn long(&self) -> String {
        let chat = voice::name();
        match self {
            Self::NotLetIn => format!("{chat} did not let you in yet. These steps fix it, and you only do them once"),
            Self::WrongId => "That ID did not work. Copy it once more".into(),
            Self::Redirect => "The address is missing. Add it, then click Save Changes".into(),
            Self::NotPublic => "Public Client is still off. Turn it on, then click Save Changes".into(),
            _ => self.short(),
        }
    }
}

impl Stage {
    /// What to say, and the one button beside it.
    pub fn say(&self) -> (String, Button) {
        let chat = voice::name();
        match self {
            Self::Offer => ("See who is talking".into(), button(format!("Connect {chat}"), true, Pick::Voice)),
            Self::Waiting => (format!("Click Authorize in {chat}"), button(format!("Show {chat}"), false, Pick::ShowChat)),
            Self::On => ("Connected".into(), button("Disconnect", false, Pick::Voice)),
            Self::Trouble(t) => (t.short(), match t.step() {
                Some(Step::Make) => button("Set up", true, Pick::Guide(Step::Make)),
                Some(step) => button("Fix it", true, Pick::Guide(step)),
                None => button("Try again", true, Pick::Voice),
            }),
        }
    }

    pub fn trouble(&self) -> Option<&Trouble> {
        if let Self::Trouble(t) = self { Some(t) } else { None }
    }
}

/// One step as it is shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub step: Step,
    pub title: String,
    pub text: String,
    pub warn: Option<String>,
    pub main: Button,
    pub other: Option<Button>,
}

/// `gone` is true once the website of this step was opened.
pub fn shown(step: Step, gone: bool, stage: &Stage, warn: Option<String>) -> Shown {
    let chat = voice::name();
    let warn = warn.or(stage.trouble().filter(|t| t.step().is_none_or(|s| s == step)).map(Trouble::long));
    let (title, text, main, other) = match step {
        Step::Make => (
            format!("Make a {chat} app"),
            "Click New Application, type any name, tick the box, then click Create.".to_string(),
            if gone { button("Next", true, Pick::Guide(Step::Copy)) } else { button(format!("Open {chat}'s website"), true, Pick::CreateApp) },
            Some(if gone { button("Open the website again", false, Pick::CreateApp) } else { button("I already have one", false, Pick::Guide(Step::Copy)) }),
        ),
        Step::Copy => (
            "Copy its ID".into(),
            "On the page of your new app, find Application ID and click Copy. Then come back here.".into(),
            button("Paste the ID", true, Pick::PasteApp),
            Some(button("Open the website again", false, Pick::Site)),
        ),
        Step::Allow => (
            "Change two settings".into(),
            "Turn on Public Client. Click Add Redirect and paste the address. Then click Save Changes.".into(),
            if gone { button("I saved it", true, Pick::Guide(Step::Approve)) } else { button("Copy address and open page", true, Pick::AppPage) },
            Some(if gone { button("Copy address and open page again", false, Pick::AppPage) } else { button("I already did this", false, Pick::Guide(Step::Approve)) }),
        ),
        Step::Approve => {
            let (_, mut main) = if *stage == Stage::Waiting { stage.say() } else { Stage::Offer.say() };
            // There is nothing quieter beside it here.
            main.main = true;
            (format!("Connect {chat}"), format!("{chat} asks if this is all right. Click Authorize there, and you are done."), main, None)
        }
    };
    Shown { step, title, text, warn, main, other }
}

/// Lets a development build show how each trouble looks, as
/// `SKYLIGHT_TROUBLE=NotLetIn`.
pub fn pretended() -> Option<Trouble> {
    if !cfg!(debug_assertions) {
        return None;
    }
    Some(match std::env::var("SKYLIGHT_TROUBLE").ok()?.as_str() {
        "NotOpen" => Trouble::NotOpen,
        "NotLetIn" => Trouble::NotLetIn,
        "Cancelled" => Trouble::Cancelled,
        "Offline" => Trouble::Offline,
        "WrongId" => Trouble::WrongId,
        "Redirect" => Trouble::Redirect,
        "NotPublic" => Trouble::NotPublic,
        "Expired" => Trouble::Expired,
        said => Trouble::Other(said.into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_trouble_has_a_way_out() {
        let leads = |t: Trouble| Stage::Trouble(t).say().1;
        for (t, step) in [
            (Trouble::NotLetIn, Step::Make), (Trouble::WrongId, Step::Copy),
            (Trouble::Redirect, Step::Allow), (Trouble::NotPublic, Step::Allow),
        ] {
            assert_eq!(leads(t).pick, Pick::Guide(step));
        }
        // Nobody has to make an app for these.
        for t in [Trouble::NotOpen, Trouble::Cancelled, Trouble::Offline, Trouble::Expired, Trouble::Other("x".into())] {
            let b = leads(t);
            assert!(b.main && b.pick == Pick::Voice, "{}", b.text);
        }
    }

    #[test]
    fn a_step_has_one_main_button() {
        for step in Step::ALL {
            for gone in [false, true] {
                for stage in [Stage::Offer, Stage::Waiting, Stage::Trouble(Trouble::Cancelled)] {
                    let s = shown(step, gone, &stage, None);
                    assert!(s.main.main && !s.other.is_some_and(|b| b.main), "{step:?}");
                }
            }
        }
    }

    #[test]
    fn a_warning_shows_only_where_it_helps() {
        let stage = Stage::Trouble(Trouble::NotPublic);
        assert!(shown(Step::Allow, false, &stage, None).warn.is_some());
        assert!(shown(Step::Make, false, &stage, None).warn.is_none());
        assert_eq!(Step::Make.before(), None);
        assert_eq!(Step::Approve.before(), Some(Step::Allow));
    }
}
