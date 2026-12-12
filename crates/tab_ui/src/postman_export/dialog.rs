use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::Arc,
};

use collection::Collections;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    *,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use serde_json::Value;

use super::convert::Export;
use crate::ui;

pub fn export_postman_collection(
    collections: &Entity<Collections>,
    path: &Path,
    window: &mut Window,
    cx: &mut App,
) {
    if let Some(export) = collections
        .read(cx)
        .collection(path)
        .map(Export::collection)
    {
        ExportDialog::open(export, window, cx);
    }
}

pub(crate) fn export_environment(
    name: &str,
    variables: &[(String, String)],
    secrets: &BTreeSet<String>,
    window: &mut Window,
    cx: &mut App,
) {
    ExportDialog::open(Export::environment(name, variables, secrets), window, cx);
}

struct ExportDialog {
    filename: String,
    document: Arc<Value>,
    warnings: Vec<String>,
    saved: Option<PathBuf>,
    error: Option<SharedString>,
    saving: bool,
}

impl ExportDialog {
    fn open(export: Export, window: &mut Window, cx: &mut App) {
        let view = cx.new(|_| Self {
            filename: export.filename,
            document: Arc::new(export.document),
            warnings: export.omissions.messages().collect(),
            saved: None,
            error: None,
            saving: false,
        });
        window.open_dialog(cx, move |dialog, _, _| {
            dialog.title("Export to Postman").child(view.clone())
        });
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.saving = true;
        self.error = None;
        cx.notify();
        let document = self.document.clone();
        ui::save_file(
            &self.filename,
            "Could not export to Postman",
            window,
            cx,
            move || {
                let mut bytes = serde_json::to_vec_pretty(&*document)?;
                bytes.push(b'\n');
                Ok(bytes)
            },
            |this, result, cx| {
                this.saving = false;
                match result {
                    Ok(path) => this.saved = path,
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            },
        )
        .detach();
    }
}

impl Render for ExportDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .gap_3()
            .text_sm()
            .child("Exports saved data. Review the JSON before sharing. URLs, ordinary variables, custom headers, bodies, and scripts may contain secrets written as text.")
            .children(self.warnings.iter().cloned().map(|warning| div().child(warning)))
            .when_some(self.error.clone(), |this, error| {
                this.child(div().text_color(cx.theme().danger).child(error))
            })
            .child(h_flex().justify_end().gap_2()
                .when_some(self.saved.clone(), |this, path| {
                    this.child(ui::saved_file_button("saved-postman-json", path))
                })
                .child(Button::new("close-postman-export")
                    .label(if self.saved.is_some() { "Done" } else { "Cancel" })
                    .on_click(|_, window, cx| window.close_dialog(cx)))
                .when(self.saved.is_none(), |this| {
                    this.child(Button::new("save-postman-json")
                        .primary()
                        .label("Save JSON")
                        .disabled(self.saving)
                        .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))))
                }))
    }
}
