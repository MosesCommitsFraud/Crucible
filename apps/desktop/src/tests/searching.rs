//! Looks for words in all files of a thread.

use crucible_proto::{Found, Strictly};

use super::{Window, scene, texts};

#[test]
fn words_are_looked_for_as_strictly_as_the_user_wants() {
    let mut window = Window::new(|app| {
        *app = scene("files-found");
        app.language = rune::system_languages().first().cloned();
    });
    window.settle();
    let texts = texts();
    let results = (texts.results_count)(6).replacen('6', "6+", 1);
    let said = texts.results_in.replacen("{}", &results, 1);
    assert!(window.shows(&said.replacen("{}", &(texts.files_changed_in)(3), 1)));
    let wanted = |window: &mut Window| window.rt.state.files.wanted();
    window.click("/options/case");
    window.click("/options/pattern");
    let how = Strictly { case: true, whole: false, pattern: true };
    assert_eq!(wanted(&mut window), Some(("log".into(), how)));
    let none = Found { invalid: true, ..Found::default() };
    window.rt.update(|app, _| app.files.found("log".into(), how, none));
    window.settle();
    assert!(window.shows(texts.invalid_pattern) && window.shows(texts.no_results));
    window.click("/options/pattern");
    assert!(wanted(&mut window).is_some_and(|it| it.1 == Strictly { case: true, ..Strictly::default() }));
}
