//! How the daemon has short texts written, as the user set it.

use crucible_proto::{Chosen, Generator, OwnNaming, ThreadId, Writing, WritingNow};
use rune::TextEdit;

use crate::app::App;
use crate::picker::Wish;

/// What the user says about it in their own words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Say {
    Titles,
    Style,
    Prefix,
    Naming,
    Guides,
}

impl Say {
    const ALL: [Self; 5] = [Self::Titles, Self::Style, Self::Prefix, Self::Naming, Self::Guides];

    pub fn of(self, writing: &mut Writing) -> &mut String {
        match self {
            Self::Titles => &mut writing.titles,
            Self::Style => &mut writing.style_words,
            Self::Prefix => &mut writing.prefix,
            Self::Naming => &mut writing.naming_words,
            Self::Guides => &mut writing.guide_words,
        }
    }

    /// The same of a project, if it can say it differently.
    pub fn of_project(self, own: &mut OwnNaming) -> Option<&mut Option<String>> {
        match self {
            Self::Titles | Self::Style | Self::Guides => None,
            Self::Prefix => Some(&mut own.prefix),
            Self::Naming => Some(&mut own.naming_words),
        }
    }
}

/// The fields for that, as far as they are typed.
#[derive(Default)]
pub struct Said([TextEdit; 5]);

impl Said {
    pub fn get(&self, say: Say) -> &TextEdit {
        &self.0[say as usize]
    }

    pub fn edit(&mut self, say: Say) -> &mut TextEdit {
        &mut self.0[say as usize]
    }
}

impl App {
    /// It holds here at once, so that whatever is set next builds on it before the daemon answered.
    pub fn set_writing(&mut self, change: impl FnOnce(&mut Writing)) {
        let Some(now) = &mut self.writing else { return };
        let mut next = now.writing.clone();
        change(&mut next);
        if next == now.writing {
            return;
        }
        now.writing = next.clone();
        now.writer = next.writer.clone().or(now.writer.take());
        now.forge_writer = next.forge_writer.clone().or(next.writer.clone()).or(now.forge_writer.take());
        now.guide_writer = next.guide_writer.clone().or(now.guide_writer.take());
        if let Some(link) = &self.link {
            link.writing(Some(next));
        }
        self.read_said();
        self.leave_guides();
    }

    /// As it is for the project whose settings are shown, or for all.
    pub fn writing_here(&self) -> Option<Writing> {
        Some(self.writing.as_ref()?.writing.of(self.scope()))
    }

    /// What the project shown says itself.
    pub fn own_naming(&self) -> Option<OwnNaming> {
        let projects = &self.writing.as_ref()?.writing.projects;
        self.scope().map(|it| projects.get(&it).cloned().unwrap_or_default())
    }

    /// Changes what the project shown says itself. Without one it does nothing.
    pub fn change_own_naming(&mut self, change: impl FnOnce(&mut OwnNaming)) {
        let Some(project) = self.scope() else { return };
        self.set_writing(|it| {
            let own = it.projects.entry(project).or_default();
            change(own);
            if *own == OwnNaming::default() {
                it.projects.remove(&project);
            }
        });
    }

    pub fn writing_known(&mut self, now: WritingNow) {
        self.generators.accounts = now.generators.iter().map(Generator::account).collect();
        self.writing = Some(now);
        self.read_said();
        if self.guide_now().is_none() {
            self.look_at_guide();
        }
        self.leave_guides();
    }

    /// It may have changed in another window, and who writes depends on what is left of the limits.
    pub fn ask_writing(&self) {
        if let Some(link) = &self.link {
            link.writing(None);
        }
    }

    pub fn read_said(&mut self) {
        let Some(mut writing) = self.writing_here() else { return };
        for say in Say::ALL {
            let edit = self.said.edit(say);
            if !edit.focused {
                *edit = TextEdit::new(std::mem::take(say.of(&mut writing)));
            }
        }
    }

    /// What was typed counts as soon as one is somewhere else.
    pub fn keep_said(&mut self, say: Say) {
        let typed = self.said.get(say).text.trim().to_owned();
        let project = self.scope().is_some() && say.of_project(&mut OwnNaming::default()).is_some();
        if !project {
            return self.set_writing(|it| *say.of(it) = typed);
        }
        // What is as for all projects stays so until something else is typed.
        if self.writing_here().is_some_and(|mut it| *say.of(&mut it) != typed) {
            self.change_own_naming(|it| {
                if let Some(own) = say.of_project(it) {
                    *own = Some(typed);
                }
            });
        }
    }

    /// Back to how it was before the user said anything.
    pub fn unsay(&mut self, say: Say) {
        if self.scope().is_some() && say.of_project(&mut OwnNaming::default()).is_some() {
            self.change_own_naming(|it| {
                if let Some(own) = say.of_project(it) {
                    *own = None;
                }
            });
            let mut now = self.writing_here().unwrap_or_default();
            *self.said.edit(say) = TextEdit::new(std::mem::take(say.of(&mut now)));
            return;
        }
        let usual = std::mem::take(say.of(&mut Writing::default()));
        *self.said.edit(say) = TextEdit::new(usual.clone());
        self.set_writing(|it| *say.of(it) = usual);
    }

    pub fn write_title(&mut self, thread: ThreadId) {
        if let Some(link) = &self.link
            && self.retitling.insert(thread)
        {
            link.write_title(thread);
        }
    }

    /// Who writes at the moment, whether the user chose it or not.
    pub fn writer(&self, wish: Wish) -> Option<&Chosen> {
        let now = self.writing.as_ref()?;
        match wish {
            Wish::Writer => now.writer.as_ref(),
            Wish::ForgeWriter => now.forge_writer.as_ref(),
            Wish::GuideWriter => now.guide_writer.as_ref(),
            Wish::Message | Wish::Start | Wish::Fallback => None,
        }
    }
}
