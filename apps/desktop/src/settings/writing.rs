//! With which model, and in whose words, titles, branches, commits and pull requests are written.

use crucible_kit::{Look, Texts, ground};
use crucible_proto::{Chosen, Naming, OwnWriting, Style, Writing};
use crucible_theme::{font, size};
use rune::{El, Tx, col, row};
use rune_kit::{ControlSize, Switch, TextArea, TextAreaMetrics, TextInput};

use super::lines::{Pick, held, line_noted, line_with, put_back, switch};
use super::looks::fold::fold;
use super::scope::{Origin, signs};
use super::{group, setting, starts};
use crate::app::App;
use crate::picker::Wish;
use crate::writing::Say;

/// What makes something as it is for all projects again. One for each thing, as nothing else can be told to it.
type Clear = fn(&mut App);

/// The rows for titles, and `more` that is about how texts are shown. Without a daemon that writes, only that.
/// `fixed` is for what a project cannot do differently.
pub fn titles(app: &App, look: &Look, fixed: &Look, more: El, layer: &mut Vec<El>) -> Vec<El> {
    let texts = look.texts;
    let known = app.writing.is_some();
    let model = known.then(|| starts::model(app, Wish::Writer, look, layer));
    let words = known.then(|| {
        let field = Field {
            say: Say::Titles,
            key: "title-words",
            name: texts.title_words,
            detail: texts.title_words_detail,
            hint: texts.title_words_hint,
        };
        field.row(app, look, layer)
    });
    let more = words.into_iter().chain([more]).collect();
    model.into_iter().chain([fold(app, fixed, more, |it| &mut it.writing)]).collect()
}

/// What commits and pull requests follow.
pub fn commits(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    const STYLES: [Style; 3] = [Style::Project, Style::Conventional, Style::Own];
    let (texts, now, usual) = (look.texts, app.writing_here()?, Writing::default());
    let details = [texts.style_project_detail, texts.style_conventional_detail, texts.style_own_detail];
    let place = |style| STYLES.iter().position(|it| *it == style).unwrap_or(0);
    let names = [texts.style_project, texts.style_conventional, texts.own_words];
    let style = Pick {
        key: "style-field",
        name: texts.commit_style,
        detail: None,
        choices: &names,
        chosen: Some(place(now.style)),
        usual: place(usual.style),
        wide: 224.0,
        picture: None,
    };
    let style = style.field(app, look, layer, |app, at, _| {
        let style = STYLES[at.min(STYLES.len() - 1)];
        match app.scope() {
            Some(_) => app.change_own_writing(|it| it.style = Some(style)),
            None => app.set_writing(|it| it.style = style),
        }
    });
    let signs = Value {
        key: "origin-style",
        own: |it| it.style,
        all: |it| it.style,
        clear: |app| app.set_writing(|it| it.projects.values_mut().for_each(|it| it.style = None)),
        back: |app, _| match app.scope() {
            Some(_) => app.change_own_writing(|it| it.style = None),
            None => app.set_writing(|it| it.style = Style::default()),
        },
    };
    let signs = signs.signs(app, look, layer, |it| names[place(it)].to_owned());
    let detail = Some(details[place(now.style)]);
    let style = line_with(look, texts.commit_style, detail, Some(signs))
        .key("line")
        .hover_group()
        .child(held(look, style));
    let words = (now.style == Style::Own)
        .then(|| area(app, look, Say::Style, texts.style_words, texts.style_words_hint));
    let switch = switch(look, texts.follows_templates, now.templates, |app, at, _| match app.scope() {
        Some(_) => app.change_own_writing(|it| it.templates = Some(at == 1)),
        None => app.set_writing(|it| it.templates = at == 1),
    });
    let signs = Value {
        key: "origin-templates",
        own: |it| it.templates,
        all: |it| it.templates,
        clear: |app| app.set_writing(|it| it.projects.values_mut().for_each(|it| it.templates = None)),
        back: |app, _| match app.scope() {
            Some(_) => app.change_own_writing(|it| it.templates = None),
            None => app.set_writing(|it| it.templates = Writing::default().templates),
        },
    };
    let signs = signs.signs(app, look, layer, |it| if it { texts.on } else { texts.off }.to_owned());
    let detail = Some(texts.follows_templates_detail);
    let templates = line_with(look, texts.follows_templates, detail, Some(signs))
        .key("templates")
        .hover_group()
        .child(switch);
    let rows = vec![
        col().key("style").w_full().child(style).children(words),
        fold(app, look, vec![templates, separate(app, FORGE, look, layer)], |it| &mut it.commits),
        guides(app, &Look { fixed: app.scope().map(|_| texts.set_for_all).or(look.fixed), ..look.clone() }),
    ];
    let own = now.guides.then(|| {
        let words = Field {
            say: Say::Guides,
            key: "guide-words",
            name: texts.guide_words,
            detail: texts.guide_words_detail,
            hint: texts.guide_words_hint,
        };
        [separate(app, GUIDES, look, layer), words.row(app, look, layer)]
    });
    let rows = rows.into_iter().chain(own.into_iter().flatten()).collect();
    Some(group(look, "commits", Some(texts.commits_and_pulls), rows))
}

/// Whether an agent may write guides through pull requests.
fn guides(app: &App, look: &Look) -> El {
    let (texts, on) = (look.texts, app.guides_on());
    setting(
        look,
        "guides",
        texts.review_guides,
        Some(texts.review_guides_detail),
        &[texts.off, texts.on],
        (Some(on.into()), Some(0)),
        |app, at, _| app.set_writing(|it| it.guides = at == 1),
    )
}

/// A model for some of the texts, if it is not the one for the others.
#[derive(Clone, Copy)]
struct Separate {
    wish: Wish,
    /// Who writes them otherwise.
    usual: Wish,
    key: &'static str,
    said: fn(&Texts) -> [&'static str; 3],
}

/// All that goes to the forge.
const FORGE: Separate = Separate {
    wish: Wish::ForgeWriter,
    usual: Wish::Writer,
    key: "forge-writer",
    said: |it| [it.forge_writer, it.forge_writer_detail, it.forge_writer_own],
};

const GUIDES: Separate = Separate {
    wish: Wish::GuideWriter,
    usual: Wish::GuideWriter,
    key: "guide-writer",
    said: |it| [it.guide_writer, it.guide_writer_detail, it.guide_writer_own],
};

fn separate(app: &App, it: Separate, look: &Look, layer: &mut Vec<El>) -> El {
    let Separate { wish, usual, key, said } = it;
    let [name, detail, own] = said(look.texts);
    let on = app.default_model(wish).is_some();
    let usual = app.writer(usual).cloned();
    let model = on.then(|| starts::fields(app, wish, name, look, layer).gap(8.0));
    let switch = Switch::new(on)
        .key("own")
        .label(own)
        .hide_label()
        .control_size(ControlSize::Regular)
        .disabled(!on && usual.is_none())
        .on_toggle(move |app: &mut App| {
            let own = usual.clone().filter(|_| !on);
            app.choose_default(wish, own);
        })
        .build(&look.theme.kit)
        .min_h(size::TARGET)
        .center_y();
    let fields = row().key("all").gap(8.0).center_y().flex_wrap().justify_end();
    let signs = model_signs(app, wish, look, layer);
    line_with(look, name, Some(detail), Some(signs))
        .key(key)
        .hover_group()
        .child(fields.children(model).child(switch))
}

/// Something that a project can say as well as all.
struct Value<T> {
    key: &'static str,
    own: fn(&OwnWriting) -> Option<T>,
    all: fn(&Writing) -> T,
    clear: Clear,
    back: fn(&mut App, &mut Tx),
}

impl<T: PartialEq + 'static> Value<T> {
    /// Where the value comes from, and the way back.
    fn signs(self, app: &App, look: &Look, layer: &mut Vec<El>, said: impl Fn(T) -> String) -> El {
        let Self { key, own, all, clear, back } = self;
        let writing = app.writing.as_ref().map(|it| it.writing.clone()).unwrap_or_default();
        let (now, usual, here) = (all(&writing), all(&Writing::default()), app.own_writing());
        let changed = now != usual;
        let set = here.as_ref().map_or(changed, |it| own(it).is_some());
        let origin = Origin {
            key,
            own: here.as_ref().and_then(own).map(&said),
            all: changed.then(|| said(now)),
            usual: said(usual),
            others: app.others_say(&writing.projects, |it| own(it).map(&said)),
            clear,
        };
        signs(app, look, layer, origin, set.then_some(back))
    }
}

/// The same for the model of some of the texts.
pub(super) fn model_signs(app: &App, wish: Wish, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let value: Value<Option<Chosen>> = match wish {
        Wish::ForgeWriter => Value {
            key: "origin-forge-writer",
            own: |it| it.forge_writer.clone(),
            all: |it| it.forge_writer.clone(),
            clear: |app| app.set_writing(|it| it.projects.values_mut().for_each(|it| it.forge_writer = None)),
            back: |app, _| app.unchoose_writer(Wish::ForgeWriter),
        },
        Wish::GuideWriter => Value {
            key: "origin-guide-writer",
            own: |it| it.guide_writer.clone(),
            all: |it| it.guide_writer.clone(),
            clear: |app| app.set_writing(|it| it.projects.values_mut().for_each(|it| it.guide_writer = None)),
            back: |app, _| app.unchoose_writer(Wish::GuideWriter),
        },
        _ => Value {
            key: "origin-writer",
            own: |it| it.writer.clone().map(Some),
            all: |it| it.writer.clone(),
            clear: |app| app.set_writing(|it| it.projects.values_mut().for_each(|it| it.writer = None)),
            back: |app, _| app.unchoose_writer(Wish::Writer),
        },
    };
    // Without one of its own it is the model for the rest, which the first of them leaves to the daemon.
    let none = if wish == Wish::Writer { texts.chosen_by_itself } else { texts.writer_model };
    let said = |it: Option<Chosen>| it.map_or_else(|| none.to_owned(), |it| starts::called(app, &it));
    value.signs(app, look, layer, said)
}

/// The same for what is said in the user's words.
fn words_signs(app: &App, look: &Look, layer: &mut Vec<El>, say: Say) -> El {
    const CLEAR: [Clear; 5] = [
        |app| unsay_everywhere(app, Say::Titles),
        |app| unsay_everywhere(app, Say::Style),
        |app| unsay_everywhere(app, Say::Prefix),
        |app| unsay_everywhere(app, Say::Naming),
        |app| unsay_everywhere(app, Say::Guides),
    ];
    const KEYS: [&str; 5] =
        ["origin-titles", "origin-style-words", "origin-prefix", "origin-naming-words", "origin-guide-words"];
    let said = |it: String| if it.is_empty() { look.texts.no_words.to_owned() } else { it };
    let mut writing = app.writing.as_ref().map(|it| it.writing.clone()).unwrap_or_default();
    let (now, usual) = (say.of(&mut writing).clone(), say.of(&mut Writing::default()).clone());
    let own = app.own_writing().map(|mut it| say.of_project(&mut it).take());
    let set = own.as_ref().map_or(now != usual, Option::is_some);
    let others = app.others_say(&writing.projects, |it| say.of_project(&mut it.clone()).take().map(said));
    let origin = Origin {
        key: KEYS[say as usize],
        own: own.flatten().map(said),
        all: (now != usual).then(|| said(now)),
        usual: said(usual),
        others,
        clear: CLEAR[say as usize],
    };
    let reset = set.then(|| put_back(look, move |app, _| app.unsay(say)));
    row().key("signs").gap(6.0).center_y().child(origin.sign(app, look, layer)).children(reset)
}

fn unsay_everywhere(app: &mut App, say: Say) {
    app.set_writing(|it| it.projects.values_mut().for_each(|it| *say.of_project(it) = None));
}

/// How the branch of a new worktree is named.
pub fn branches(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    const NAMINGS: [Naming; 3] = [Naming::Prefix, Naming::Kind, Naming::Own];
    let (texts, now) = (look.texts, app.writing_here()?);
    let place = |naming| NAMINGS.iter().position(|it| *it == naming).unwrap_or(0);
    let names = [texts.naming_prefix, texts.naming_kind, texts.own_words];
    let naming = Pick {
        key: "naming",
        name: texts.branch_naming,
        detail: None,
        choices: &names,
        chosen: Some(place(now.naming)),
        usual: 0,
        wide: 160.0,
        picture: None,
    };
    let naming = naming.field(app, look, layer, |app, at, _| {
        let naming = NAMINGS[at.min(NAMINGS.len() - 1)];
        match app.scope() {
            Some(_) => app.change_own_writing(|it| it.naming = Some(naming)),
            None => app.set_writing(|it| it.naming = naming),
        }
    });
    let signs = Value {
        key: "origin-naming",
        own: |it| it.naming,
        all: |it| it.naming,
        clear: |app| app.set_writing(|it| it.projects.values_mut().for_each(|it| it.naming = None)),
        back: |app, _| match app.scope() {
            Some(_) => app.change_own_writing(|it| it.naming = None),
            None => app.set_writing(|it| it.naming = Naming::default()),
        },
    };
    let reset = Some(signs.signs(app, look, layer, |it| names[place(it)].to_owned()));
    let note = (now.naming == Naming::Kind).then_some(texts.naming_kind_detail);
    let naming = line_noted(look, texts.branch_naming, Some(texts.branch_naming_detail), note, reset)
        .key("naming")
        .hover_group()
        .child(held(look, naming));
    let more = match now.naming {
        Naming::Prefix => Some(prefix(app, look, layer)),
        Naming::Kind => None,
        Naming::Own => {
            let field = Field {
                say: Say::Naming,
                key: "naming-words",
                name: texts.naming_words,
                detail: texts.naming_words_detail,
                hint: texts.naming_words_hint,
            };
            Some(field.row(app, look, layer))
        }
    };
    let rows = [naming].into_iter().chain(more).collect();
    Some(group(look, "branches", Some(texts.branches), rows))
}

fn prefix(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let signs = words_signs(app, look, layer, Say::Prefix);
    let field = TextInput::new(app.said.get(Say::Prefix))
        .label(texts.branch_prefix)
        .placeholder(texts.no_prefix)
        .on_edit(|app: &mut App| app.said.edit(Say::Prefix))
        .on_submit(|app: &mut App, _| app.keep_said(Say::Prefix))
        .build(&look.theme.kit)
        .key("prefix-field")
        .w(215.0)
        .h(32.0)
        .fill(ground(look))
        .border(1.0, look.theme.t.input);
    line_with(look, texts.branch_prefix, Some(texts.branch_prefix_detail), Some(signs))
        .key("prefix")
        .hover_group()
        .child(held(look, kept(field, Say::Prefix)))
}

/// What was typed counts as soon as one is somewhere else.
fn kept(field: El, say: Say) -> El {
    row().key("field").child(field).on_focus_within_change(move |app: &mut App, within, _: &mut Tx| {
        if !within {
            app.keep_said(say);
        }
    })
}

/// What a model is told in the user's words.
struct Field<'a> {
    say: Say,
    key: &'static str,
    name: &'a str,
    detail: &'a str,
    hint: &'a str,
}

impl Field<'_> {
    fn row(self, app: &App, look: &Look, layer: &mut Vec<El>) -> El {
        let signs = words_signs(app, look, layer, self.say);
        let line = line_with(look, self.name, Some(self.detail), Some(signs)).hover_group();
        let words = area(app, look, self.say, self.name, self.hint);
        col().key(self.key).w_full().child(line.key("line")).child(words)
    }
}

/// A field of a few lines below what it is about.
fn area(app: &App, look: &Look, say: Say, label: &str, hint: &str) -> El {
    const WIDEST: f32 = 672.0;
    let t = &look.theme.t;
    let mut kit = look.theme.kit.clone();
    kit.metrics.text_area = Some(TextAreaMetrics { style: font::UI, padding: 0.0 });
    let edit = app.said.get(say);
    let words = TextArea::new(edit)
        .plain()
        .label(label)
        .placeholder(hint)
        .auto_grow(4, 12)
        .width(None)
        .on_edit(move |app: &mut App| app.said.edit(say))
        .build(&kit)
        .key("words");
    let frame = row()
        .w_full()
        .px(12.0)
        .py(6.0)
        .radius(size::CONTROL_RADIUS)
        .fill(ground(look))
        .border(1.0, if edit.focused { look.focus } else { t.input })
        .child(words.grow(1.0));
    row()
        .key("say")
        .w_full()
        .max_w(WIDEST + 32.0)
        .px(16.0)
        .pb(18.0)
        .child(held(look, kept(frame, say)).grow(1.0))
}
