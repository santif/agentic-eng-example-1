//! Project-agnostic `ratatui` terminal UI toolkit with multi-theme palettes, shell layout,
//! navigable tables, modal forms, structured refusal panels, and headless `TestBackend` helpers.

pub mod modal;
pub mod refusal;
pub mod shell;
pub mod table;
pub mod testing;
pub mod theme;

pub use modal::{
    FormField, FormState, centered_rect, render_confirm_dialog, render_form_modal,
    render_help_overlay,
};
pub use refusal::{RefusalDetail, StructuredRefusal, render_refusal_panel};
pub use shell::{KeyHint, NavItem, ShellHeader, ShellProps, Toast, ToastLevel, render_shell};
pub use table::{SelectableListState, render_data_table};
pub use theme::{ColorMode, Theme, ThemeId};

#[cfg(test)]
mod tests {
    use ratatui::layout::Constraint;

    use super::*;

    #[test]
    fn renders_shell_and_data_table_across_all_themes_and_no_color() {
        let header = ShellHeader {
            app_title: "Demo Console".to_owned(),
            profile_badge: Some("dev".to_owned()),
            identity_label: Some("user@example.test".to_owned()),
            workspace_badge: Some("REVIEWER".to_owned()),
            clock_label: Some("10:00 UTC".to_owned()),
        };
        let nav = vec![
            NavItem {
                label: "Queue".to_owned(),
                shortcut: Some("1".to_owned()),
            },
            NavItem {
                label: "Archive".to_owned(),
                shortcut: Some("2".to_owned()),
            },
        ];
        let hints = vec![KeyHint::new("?", "Help"), KeyHint::new("q", "Quit")];
        let toast = Toast {
            level: ToastLevel::Success,
            text: "Synced".to_owned(),
        };
        let rows = vec![
            vec!["ITM-001".to_owned(), "Ready".to_owned()],
            vec!["ITM-002".to_owned(), "Pending".to_owned()],
        ];

        for id in ThemeId::ALL {
            for mode in [ColorMode::Color, ColorMode::NoColor] {
                let theme = Theme::new(id, mode);
                let out = testing::render_to_string(100, 24, |f| {
                    let area = f.area();
                    let body = render_shell(
                        f,
                        area,
                        &theme,
                        &ShellProps {
                            header: &header,
                            nav_items: &nav,
                            active_nav: 0,
                            nav_focused: false,
                            toast: Some(&toast),
                            hints: &hints,
                        },
                    );
                    render_data_table(
                        f,
                        body,
                        &theme,
                        "Items",
                        &["Code", "Status"],
                        &rows,
                        &[Constraint::Length(12), Constraint::Min(10)],
                        Some(0),
                        true,
                        "No items",
                    );
                });
                assert!(out.contains("Demo Console"), "missing title for {id:?}");
                assert!(out.contains("WORKSPACE: REVIEWER"));
                assert!(out.contains("ITM-001"));
                assert!(out.contains("Synced"));
            }
        }
    }

    #[test]
    fn selectable_list_navigates_and_wraps() {
        let mut st = SelectableListState::default();
        st.clamp(3);
        assert_eq!(st.selected, Some(0));
        st.select_prev(3);
        assert_eq!(st.selected, Some(2));
        st.select_next(3);
        assert_eq!(st.selected, Some(0));
        st.select_last(3);
        assert_eq!(st.selected, Some(2));
        st.select_first(3);
        assert_eq!(st.selected, Some(0));
        st.clamp(0);
        assert_eq!(st.selected, None);
    }

    #[test]
    fn renders_form_confirm_help_and_refusal_panels() {
        let theme = Theme::new(ThemeId::Tactile, ColorMode::Color);

        let mut form = FormState::new(vec![
            FormField::new("code", "Code").with_placeholder("ABC-1"),
            FormField::new("secret", "Token").masked(),
        ]);
        form.push_char('X');
        form.next_field();
        form.push_char('p');
        form.push_char('w');
        form.set_error("code", "must be unique");
        assert_eq!(form.value("code"), "X");
        assert_eq!(form.value("secret"), "pw");

        let form_out = testing::render_to_string(90, 24, |f| {
            let area = f.area();
            render_form_modal(f, area, &theme, "Create Item", &form, "Enter submit");
        });
        assert!(form_out.contains("Create Item"));
        assert!(form_out.contains("must be unique"));
        assert!(form_out.contains("**"));
        assert!(!form_out.contains("pw"));

        let confirm_out = testing::render_to_string(90, 20, |f| {
            let area = f.area();
            render_confirm_dialog(f, area, &theme, "Confirm", "Proceed with action?");
        });
        assert!(confirm_out.contains("Proceed with action?"));

        let help_out = testing::render_to_string(90, 20, |f| {
            let area = f.area();
            render_help_overlay(
                f,
                area,
                &theme,
                "Shortcuts",
                &[KeyHint::new("r", "Refresh")],
            );
        });
        assert!(help_out.contains("Refresh"));

        let refusal = StructuredRefusal {
            status: 422,
            code: "validation-failed".to_owned(),
            summary: "Input violated constraints.".to_owned(),
            details: vec![RefusalDetail::new("field", "value out of bounds")],
        };
        let ref_out = testing::render_to_string(90, 10, |f| {
            let area = f.area();
            render_refusal_panel(f, area, &theme, &refusal);
        });
        assert!(ref_out.contains("HTTP 422"));
        assert!(ref_out.contains("validation-failed"));
        assert!(ref_out.contains("value out of bounds"));
    }

    #[test]
    fn wraps_footer_keybinding_hints_without_clipping_trailing_items() {
        let theme = Theme::new(ThemeId::Atelier, ColorMode::NoColor);
        let header = ShellHeader {
            app_title: "Compact Console".to_owned(),
            ..Default::default()
        };
        let hints = vec![
            KeyHint::new("1/2", "Tabs"),
            KeyHint::new("n", "Create"),
            KeyHint::new("t", "Inspect"),
            KeyHint::new("p", "Submit"),
            KeyHint::new("c", "Cancel"),
            KeyHint::new("r", "Refresh"),
            KeyHint::new("W", "Switch role"),
            KeyHint::new("?", "Help"),
            KeyHint::new("L", "Logout"),
            KeyHint::new("q", "Quit"),
        ];
        let out = testing::render_to_string(64, 16, |f| {
            let area = f.area();
            let _ = render_shell(
                f,
                area,
                &theme,
                &ShellProps {
                    header: &header,
                    nav_items: &[],
                    active_nav: 0,
                    nav_focused: false,
                    toast: None,
                    hints: &hints,
                },
            );
        });
        assert!(out.contains("1/2 Tabs"));
        assert!(out.contains("L Logout"));
        assert!(out.contains("q Quit"));
    }
}
