//! Loading is isolated from publication. Replacing the receiver discards
//! late results from an older selection, even if its worker finishes last.
use super::*;
use std::sync::mpsc::{self, Receiver, TryRecvError};

type ResultData = Result<(game_data::GameData, GameInfo, Vec<LanguageFile>), String>;
pub(super) struct Load {
    dir: PathBuf,
    stamp: Vec<Option<SystemTime>>,
    result: Receiver<ResultData>,
}

impl EditorApp {
    pub(super) fn start_loading(&mut self, dir: PathBuf) {
        if self.loading.as_ref().is_some_and(|job| job.dir == dir) {
            return;
        }
        let (tx, result) = mpsc::channel();
        let ctx = self.ctx.clone();
        let stamp = GameInfo::stamp(&dir);
        self.loading = Some(Load {
            dir: dir.clone(),
            stamp,
            result,
        });
        std::thread::spawn(move || {
            let loaded = game_data::read_game_data(&dir)
                .map(|data| (data, GameInfo::read(&dir), locale::list_languages(&dir)));
            if tx.send(loaded).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    pub(super) fn finish_loading(&mut self) {
        // A wizard's defaults and selected preset belong to one installation.
        // Publish the next snapshot only once the wizard has closed.
        if self.new_save_wizard.is_some() {
            return;
        }
        let Some(job) = self.loading.as_ref() else {
            return;
        };
        let result = match job.result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => {
                self.ctx.request_repaint_after(Duration::from_millis(150));
                return;
            }
            Err(TryRecvError::Disconnected) => Err("Game reader stopped unexpectedly".into()),
        };
        let job = self.loading.take().unwrap();
        let (data, info, languages) = match result {
            Ok(value) => value,
            Err(error) => {
                // A failed manual folder selection must not invalidate an
                // unrelated, working installation.
                if self.config.game_dir.as_ref() == Some(&job.dir) || self.item_stats.is_empty() {
                    self.game_stamp = job.stamp;
                    self.item_sync_error = Some(error.clone());
                    self.config.game_dir = Some(job.dir);
                    self.game_info = self.config.game_dir.as_deref().map(GameInfo::read);
                    self.item_stats.clear();
                    self.item_effects = Default::default();
                    self.crafting.clear();
                    self.crafting_icons.clear();
                    self.drop_sources.clear();
                    self.crafting_icons_error = None;
                    self.languages.clear();
                    self.locale = None;
                    game_data::runtime::clear();
                    self.recheck_document();
                    self.refresh_progress();
                    self.wiki.invalidate();
                }
                self.error("Could not sync game data", error);
                return;
            }
        };
        game_data::runtime::install(data.metadata);
        self.item_stats = data.items;
        self.item_effects = data.effects;
        self.crafting = data.crafting;
        self.crafting_icons = data.crafting_icons;
        self.crafting_icons_error = data.crafting_icons_error;
        self.drop_sources = data.drop_sources;
        self.game_info = Some(info);
        self.game_stamp = job.stamp;
        self.languages = languages;
        self.config.game_dir = Some(job.dir);
        self.item_sync_error = None;
        let wanted = self.config.language.as_deref().unwrap_or("EN");
        let lang = locale::find_language(&self.languages, wanted)
            .or_else(|| locale::find_language(&self.languages, "EN"))
            .or(self.languages.first())
            .cloned();
        self.set_language(lang);
        self.refresh_progress();
        self.wiki.invalidate();
        self.inventory = Default::default();
        self.recheck_document();
        if self.backups.open {
            let target = self.backups.target().map(Path::to_owned);
            self.backups.refresh(target);
        }
    }
}
