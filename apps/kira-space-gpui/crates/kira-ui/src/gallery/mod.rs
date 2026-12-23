//! One page per widget family, each drawn with every state, for the screenshots and specs.

pub mod controls;
pub mod forms;
pub mod lists;
pub mod overlay;
pub mod panels;

#[cfg(test)]
mod smoke {
    use gpui::{
        AppContext as _, Context, IntoElement, ParentElement as _, Render, TestAppContext, Window,
        point, px, size,
    };

    struct Page(bool);

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            if self.0 {
                super::lists::Lists.into_any_element()
            } else {
                super::panels::Panels.into_any_element()
            }
        }
    }

    #[gpui::test]
    fn pages_draw(cx: &mut TestAppContext) {
        cx.update(|app| {
            app.set_reduce_motion(true);
            gpui_component::init(app);
            crate::theme::apply(app);
        });
        for lists in [true, false] {
            let cx = cx.add_empty_window();
            #[cfg(feature = "record")]
            crate::mark::record::reset();
            let page = cx.new(|_| Page(lists));
            cx.draw(point(px(0.), px(0.)), size(px(1200.), px(2400.)), |_, _| {
                gpui::div().child(page)
            });
            #[cfg(feature = "record")]
            {
                let wanted: &[&str] = if lists {
                    &[
                        "gallery-list",
                        "plain-row-0",
                        "gallery-tree-row",
                        "gallery-combobox-option",
                    ]
                } else {
                    &[
                        "gallery-tab-strip-tab",
                        "gallery-log-line",
                        "gallery-split-h",
                        "gallery-step-done",
                    ]
                };
                let tree = crate::mark::record::tree();
                for id in wanted {
                    assert!(has(&tree, id), "{id} is marked");
                }
            }
        }
    }

    #[cfg(feature = "record")]
    fn has(children: &[crate::mark::record::Child], id: &str) -> bool {
        use crate::mark::record::Child;
        children.iter().any(|c| match c {
            Child::Node(n) => n.testid == id || has(&n.children, id),
            Child::Text(_) => false,
        })
    }
}
