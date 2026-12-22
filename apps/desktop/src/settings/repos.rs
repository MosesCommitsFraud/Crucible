//! The page about repositories and the servers they are on.

use crucible_kit::Look;
use crucible_proto::{MergeWay, Repos};
use rune::{El, Tx};

use super::group;
use super::lines::{Pick, line_with, switch};
use super::scope::{self, Origin, signs};
use crate::app::App;

const WAYS: [MergeWay; 4] = [MergeWay::Last, MergeWay::Merge, MergeWay::Squash, MergeWay::Rebase];

pub fn page(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let mut rows = vec![pull(app, look, layer), strip(app, look, layer), way(app, look, layer)];
    rows.extend(app.scope().and_then(|it| super::forges::of_project(app, it, look, layer)));
    let mut page =
        vec![scope::sentence(app, look, layer), group(look, "repos", Some(look.texts.repositories), rows)];
    page.extend(super::forges::groups(app, look, layer));
    page.extend(super::commits(app, look, layer));
    page
}

fn pull(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (texts, repos, own) = (look.texts, &app.state.repos, app.own_repos());
    let usual = Repos::default().pull;
    let said = |it: bool| if it { texts.on } else { texts.off }.to_owned();
    let origin = Origin {
        key: "origin-pull",
        own: own.and_then(|it| it.pull).map(said),
        all: (repos.pull != usual).then(|| said(repos.pull)),
        usual: said(usual),
        others: app.others_say(&repos.projects, |it| it.pull.map(said)),
        clear: |app| app.set_repos(|it| it.projects.values_mut().for_each(|it| it.pull = None)),
    };
    let set = own.map_or(repos.pull != usual, |it| it.pull.is_some());
    let back: fn(&mut App, &mut Tx) = |app, _| match app.scope() {
        Some(project) => app.change_own_repos(project, |it| it.pull = None),
        None => app.set_repos(|it| it.pull = Repos::default().pull),
    };
    let switch = switch(look, texts.repos_pull, repos.of(app.scope()).0, |app, at, _| match app.scope() {
        Some(project) => app.change_own_repos(project, |it| it.pull = Some(at == 1)),
        None => app.set_repos(|it| it.pull = at == 1),
    });
    let detail = if own.is_some() { texts.repos_pull_here } else { texts.repos_pull_detail };
    let signs = signs(app, look, layer, origin, set.then_some(back));
    line_with(look, texts.repos_pull, Some(detail), Some(signs)).key("pull").hover_group().child(switch)
}

fn strip(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (texts, repos, own) = (look.texts, &app.state.repos, app.own_repos());
    let usual = Repos::default().strip;
    let said = |it: bool| if it { texts.on } else { texts.off }.to_owned();
    let origin = Origin {
        key: "origin-strip",
        own: own.and_then(|it| it.strip).map(said),
        all: (repos.strip != usual).then(|| said(repos.strip)),
        usual: said(usual),
        others: app.others_say(&repos.projects, |it| it.strip.map(said)),
        clear: |app| app.set_repos(|it| it.projects.values_mut().for_each(|it| it.strip = None)),
    };
    let set = own.map_or(repos.strip != usual, |it| it.strip.is_some());
    let back: fn(&mut App, &mut Tx) = |app, _| match app.scope() {
        Some(project) => app.change_own_repos(project, |it| it.strip = None),
        None => app.set_repos(|it| it.strip = Repos::default().strip),
    };
    let switch = switch(look, texts.repos_strip, repos.of(app.scope()).1, |app, at, _| match app.scope() {
        Some(project) => app.change_own_repos(project, |it| it.strip = Some(at == 1)),
        None => app.set_repos(|it| it.strip = at == 1),
    });
    let signs = signs(app, look, layer, origin, set.then_some(back));
    line_with(look, texts.repos_strip, Some(texts.repos_strip_detail), Some(signs))
        .key("strip")
        .hover_group()
        .child(switch)
}

fn way(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (texts, repos, own) = (look.texts, &app.state.repos, app.own_repos());
    let names = [texts.merge_way_last, texts.merge_commit, texts.merge_squash, texts.merge_rebase];
    let place = |it: MergeWay| WAYS.iter().position(|other| *other == it).unwrap_or(0);
    let said = |it: MergeWay| names[place(it)].to_owned();
    let usual = MergeWay::default();
    let origin = Origin {
        key: "origin-way",
        own: own.and_then(|it| it.way).map(said),
        all: (repos.way != usual).then(|| said(repos.way)),
        usual: said(usual),
        others: app.others_say(&repos.projects, |it| it.way.map(said)),
        clear: |app| app.set_repos(|it| it.projects.values_mut().for_each(|it| it.way = None)),
    };
    let set = own.map_or(repos.way != usual, |it| it.way.is_some());
    let back: fn(&mut App, &mut Tx) = |app, _| match app.scope() {
        Some(project) => app.change_own_repos(project, |it| it.way = None),
        None => app.set_repos(|it| it.way = MergeWay::default()),
    };
    let field = Pick {
        key: "way",
        name: texts.merge_way,
        detail: None,
        choices: &names,
        chosen: Some(place(repos.of(app.scope()).2)),
        usual: 0,
        wide: 160.0,
        picture: None,
    };
    let field = field.field(app, look, layer, |app: &mut App, at, _| {
        let which = WAYS[at.min(WAYS.len() - 1)];
        match app.scope() {
            Some(project) => app.change_own_repos(project, |it| it.way = Some(which)),
            None => app.set_repos(|it| it.way = which),
        }
    });
    let detail = if own.is_some() { texts.merge_way_here } else { texts.merge_way_detail };
    let signs = signs(app, look, layer, origin, set.then_some(back));
    line_with(look, texts.merge_way, Some(detail), Some(signs)).key("way").hover_group().child(field)
}
