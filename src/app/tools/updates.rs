//! User-initiated read of this project's latest public release. No file uploads.
use super::*;
use semver::Version;
use std::sync::mpsc::{self, Receiver, TryRecvError};

type Check = Result<Version, String>;
const ENDPOINT: &str =
    "https://api.github.com/repos/PavelKotDRM/casualties_unknown_save_edit/releases/latest";
const RELEASES: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest");
#[derive(Default)]
pub(super) struct State {
    pending: Option<Receiver<Check>>,
    result: Option<Check>,
}
fn parse(body: &str) -> Check {
    let response: Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    if response["draft"] == true || response["prerelease"] == true {
        return Err("Not a stable release".into());
    }
    let tag = response["tag_name"].as_str().ok_or("Missing release tag")?;
    let version =
        Version::parse(tag.strip_prefix('v').unwrap_or(tag)).map_err(|e| e.to_string())?;
    if !version.pre.is_empty() {
        return Err("Not a stable release".into());
    }
    Ok(version)
}
fn check() -> Check {
    let mut response = ureq::get(ENDPOINT)
        .header(
            "User-Agent",
            concat!("cu-save-editor/", env!("CARGO_PKG_VERSION")),
        )
        .header("Accept", "application/vnd.github+json")
        .config()
        .timeout_global(Some(Duration::from_secs(12)))
        .build()
        .call()
        .map_err(|e| e.to_string())?;
    let text = response
        .body_mut()
        .with_config()
        .limit(2 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| e.to_string())?;
    parse(&text)
}
impl State {
    pub(super) fn show(&mut self, ui: &mut Ui, lang: InterfaceLanguage) {
        let installed = Version::parse(env!("CARGO_PKG_VERSION")).expect("Cargo version");
        ui.heading(format!("{} v{installed}", lang.text("Editor")));
        ui.label(
            lang.text(
                "Check GitHub for a stable release. Saves and settings stay on this computer.",
            )
            .into_owned(),
        );
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(result) => {
                    self.result = Some(result);
                    self.pending = None;
                }
                Err(TryRecvError::Disconnected) => {
                    self.pending = None;
                    self.result = Some(Err("Check interrupted".into()));
                }
                Err(TryRecvError::Empty) => {
                    ui.spinner();
                    ui.ctx().request_repaint_after(Duration::from_millis(150));
                }
            }
        }
        if ui
            .add_enabled(
                self.pending.is_none(),
                egui::Button::new(lang.text("Check now").into_owned()),
            )
            .clicked()
        {
            self.result = None;
            let (tx, rx) = mpsc::channel();
            self.pending = Some(rx);
            std::thread::spawn(move || {
                let _ = tx.send(check());
            });
            ui.ctx().request_repaint();
        }
        match &self.result {
            Some(Ok(v)) => {
                ui.colored_label(
                    colors::GOOD,
                    format!(
                        "{} · v{v}",
                        lang.text(if *v > installed {
                            "Update available"
                        } else {
                            "No newer release"
                        })
                    ),
                );
            }
            Some(Err(e)) => {
                ui.colored_label(
                    colors::WARN,
                    format!("{} · {e}", lang.text("Update check failed")),
                );
            }
            None => {}
        }
        ui.hyperlink_to(lang.text("Open release page").into_owned(), RELEASES);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Opt-in live request to the project's public GitHub releases endpoint"]
    fn github_release_smoke_test() {
        let version = check().expect("public release");
        println!("GitHub returned v{version}");
    }

    #[test]
    fn checks_stable_tags_without_comparing_as_text() {
        assert!(
            parse(r#"{"tag_name":"v0.10.0"}"#).unwrap() > parse(r#"{"tag_name":"0.9.9"}"#).unwrap()
        );
        for body in [
            r#"{"tag_name":"v0.8.0-rc.1"}"#,
            r#"{"draft":true,"tag_name":"v1.0.0"}"#,
            "{}",
            "broken",
        ] {
            assert!(parse(body).is_err());
        }
    }
}
