//! How the daemon has short texts written, as the user set it.

use crucible_proto::{Chosen, Generator, OwnWriting, ThreadId, Writers, Writing, WritingNow};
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
    pub const ALL: [Self; 5] = [Self::Titles, Self::Style, Self::Prefix, Self::Naming, Self::Guides];

    pub fn of(self, writing: &mut Writing) -> &mut String {
        match self {
            Self::Titles => &mut writing.titles,
            Self::Style => &mut writing.style_words,
            Self::Prefix => &mut writing.prefix,
            Self::Naming => &mut writing.naming_words,
            Self::Guides => &mut writing.guide_words,
        }
    }

    /// The same of a project.
    pub fn of_project(self, own: &mut OwnWriting) -> &mut Option<String> {
        match self {
            Self::Titles => &mut own.titles,
            Self::Style => &mut own.style_words,
            Self::Prefix => &mut own.prefix,
            Self::Naming => &mut own.naming_words,
            Self::Guides => &mut own.guide_words,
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

/// Who will write if the daemon has nothing against it. Where nothing is chosen, it is whoever did until now.
fn after(writing: &Writing, now: Writers) -> Writers {
    let writer = writing.writer.clone();
    Writers {
        forge_writer: writing.forge_writer.clone().or(writer.clone()).or(now.forge_writer),
        writer: writer.or(now.writer),
        guide_writer: writing.guide_writer.clone().or(now.guide_writer),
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
        let (writer, forge_writer) = (now.writer.take(), now.forge_writer.take());
        let all = Writers { writer, forge_writer, guide_writer: now.guide_writer.take() };
        let before = std::mem::take(&mut now.projects);
        let own = |project| before.get(project).unwrap_or(&all).clone();
        let projects = next.projects.keys().map(|it| (*it, after(&next.of(Some(*it)), own(it))));
        now.projects = projects.collect();
        let Writers { writer, forge_writer, guide_writer } = after(&next, all);
        (now.writer, now.forge_writer, now.guide_writer) = (writer, forge_writer, guide_writer);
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
    pub fn own_writing(&self) -> Option<OwnWriting> {
        let projects = &self.writing.as_ref()?.writing.projects;
        self.scope().map(|it| projects.get(&it).cloned().unwrap_or_default())
    }

    /// Changes what the project shown says itself. Without one it does nothing.
    pub fn change_own_writing(&mut self, change: impl FnOnce(&mut OwnWriting)) {
        let Some(project) = self.scope() else { return };
        self.set_writing(|it| {
            let own = it.projects.entry(project).or_default();
            change(own);
            if *own == OwnWriting::default() {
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
        if self.scope().is_none() {
            return self.set_writing(|it| *say.of(it) = typed);
        }
        // What is as for all projects stays so until something else is typed.
        if self.writing_here().is_some_and(|mut it| *say.of(&mut it) != typed) {
            self.change_own_writing(|it| *say.of_project(it) = Some(typed));
        }
    }

    /// Back to how it was before the user said anything.
    pub fn unsay(&mut self, say: Say) {
        if self.scope().is_some() {
            self.change_own_writing(|it| *say.of_project(it) = None);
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

    /// Who writes at the moment, whether the user chose it or not, for the project whose settings are shown.
    pub fn writer(&self, wish: Wish) -> Option<&Chosen> {
        let now = self.writing.as_ref()?;
        let (writer, forge, guide) = match self.scope().and_then(|it| now.projects.get(&it)) {
            Some(own) => (&own.writer, &own.forge_writer, &own.guide_writer),
            None => (&now.writer, &now.forge_writer, &now.guide_writer),
        };
        match wish {
            Wish::Writer => writer.as_ref(),
            Wish::ForgeWriter => forge.as_ref(),
            Wish::GuideWriter => guide.as_ref(),
            Wish::Message | Wish::Start | Wish::Fallback => None,
        }
    }

    /// The model chosen for some of the texts, here or for all projects.
    pub fn chosen_writer(&self, wish: Wish) -> Option<&Chosen> {
        let all = &self.writing.as_ref()?.writing;
        let own = self.scope().and_then(|it| all.projects.get(&it));
        match wish {
            Wish::Writer => own.and_then(|it| it.writer.as_ref()).or(all.writer.as_ref()),
            Wish::ForgeWriter => {
                own.and_then(|it| it.forge_writer.as_ref()).unwrap_or(&all.forge_writer).as_ref()
            }
            Wish::GuideWriter => {
                own.and_then(|it| it.guide_writer.as_ref()).unwrap_or(&all.guide_writer).as_ref()
            }
            Wish::Message | Wish::Start | Wish::Fallback => None,
        }
    }

    /// `None` leaves the model for all short texts to the daemon, and the others to that model.
    pub fn choose_writer(&mut self, wish: Wish, chosen: Option<Chosen>) {
        let own = self.scope().is_some();
        match wish {
            Wish::Writer if own => self.change_own_writing(|it| it.writer = chosen),
            Wish::ForgeWriter if own => self.change_own_writing(|it| it.forge_writer = Some(chosen)),
            Wish::GuideWriter if own => self.change_own_writing(|it| it.guide_writer = Some(chosen)),
            Wish::Writer => self.set_writing(|it| it.writer = chosen),
            Wish::ForgeWriter => self.set_writing(|it| it.forge_writer = chosen),
            Wish::GuideWriter => self.set_writing(|it| it.guide_writer = chosen),
            Wish::Message | Wish::Start | Wish::Fallback => {}
        }
    }

    /// A project takes the model of all again, and all what they had before the user chose one.
    pub fn unchoose_writer(&mut self, wish: Wish) {
        if self.scope().is_none() {
            return self.choose_writer(wish, None);
        }
        self.change_own_writing(|it| match wish {
            Wish::Writer => it.writer = None,
            Wish::ForgeWriter => it.forge_writer = None,
            Wish::GuideWriter => it.guide_writer = None,
            Wish::Message | Wish::Start | Wish::Fallback => {}
        });
    }
}
