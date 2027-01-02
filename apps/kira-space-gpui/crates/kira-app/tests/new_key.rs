//! The question whether to make a new storage key: each way out of its window answers once.

#[cfg(test)]
mod cases {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::rc::Rc;
    use std::sync::Arc;

    use gpui::{AnyWindowHandle, Modifiers, TestAppContext, UpdateGlobal as _, VisualTestContext};
    use kira_backend::Backend;
    use kira_backend::fake::Fake;
    use kira_core::clock::Clock;
    use kira_core::persisted::{MemoryStorage, Persisted};

    type Answers = Rc<RefCell<Vec<bool>>>;

    fn started(cx: &mut TestAppContext) {
        let fake = Fake::new();
        cx.update(|cx| {
            gpui_component::init(cx);
            Clock::install_system(cx);
            Persisted::set_global(cx, Persisted(Rc::new(MemoryStorage::new(BTreeMap::new()))));
            kira_app::start(fake as Arc<dyn Backend>, cx);
        });
    }

    /// Asks and returns the window the question opened.
    fn ask(answers: &Answers, cx: &mut TestAppContext) -> AnyWindowHandle {
        let said = answers.clone();
        cx.update(|cx| {
            kira_app::new_key::ask(move |confirmed| said.borrow_mut().push(confirmed), cx)
        });
        cx.run_until_parked();
        *cx.windows().last().expect("a window opened")
    }

    fn press(button: &'static str, window: AnyWindowHandle, cx: &mut TestAppContext) {
        let mut window = VisualTestContext::from_window(window, cx);
        let bounds = window.debug_bounds(button).expect("the button is drawn");
        window.simulate_click(bounds.center(), Modifiers::none());
        window.run_until_parked();
    }

    #[gpui::test]
    fn each_button_answers_and_closes_the_window(cx: &mut TestAppContext) {
        started(cx);
        let answers = Answers::default();
        for (button, said) in [("new-key-create", true), ("new-key-later", false)] {
            let window = ask(&answers, cx);
            press(button, window, cx);
            assert_eq!(answers.borrow_mut().drain(..).collect::<Vec<_>>(), [said]);
            assert!(!cx.windows().contains(&window));
        }
    }

    #[gpui::test]
    fn closing_and_quitting_answer_not_now(cx: &mut TestAppContext) {
        started(cx);
        let answers = Answers::default();
        let window = ask(&answers, cx);
        assert!(VisualTestContext::from_window(window, cx).simulate_close());
        assert_eq!(*answers.borrow(), [false]);

        answers.borrow_mut().clear();
        let window = ask(&answers, cx);
        // A second question while one is open is answered at once.
        let second = Answers::default();
        ask(&second, cx);
        assert_eq!(*second.borrow(), [false]);
        assert!(answers.borrow().is_empty());
        cx.update(kira_app::window::quit);
        cx.run_until_parked();
        assert_eq!(*answers.borrow(), [false]);
        assert!(!cx.windows().contains(&window));
    }

    /// The Dock, a logout and a shutdown end the app without `window::quit`.
    #[gpui::test]
    fn a_system_quit_answers_before_the_end(cx: &mut TestAppContext) {
        started(cx);
        let answers = Answers::default();
        let heard = Answers::default();
        let (said, seen) = (answers.clone(), heard.clone());
        cx.update(|cx| {
            kira_app::new_key::end_on_quit(cx, move |_| {
                seen.borrow_mut().extend(said.borrow().iter().copied());
            });
        });
        ask(&answers, cx);
        cx.quit();
        assert_eq!(*heard.borrow(), [false]);
    }
}
