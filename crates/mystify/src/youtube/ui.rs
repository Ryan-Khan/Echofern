use super::*;
use crate::settings::setting_hint;

fn buttons(ui: &mut Ui, labels: &[&str], primary: Option<usize>) -> Option<usize> {
    let b = row(ui, 38.);
    let w = ((b.width() + 8.) / labels.len() as f32 - 8.).min(182.);
    labels.iter().enumerate().find_map(|(n, s)| {
        pill(
            ui,
            ("yt-action", s),
            sub(b, (w + 8.) * n as f32, 0., w, 38.),
            s,
            if w >= 176. {
                match *s {
                    "Refresh" => Some(Icon::Repeat),
                    "All playlists" => Some(Icon::Grid),
                    "Remove copy" => Some(Icon::Trash),
                    _ => None,
                }
            } else {
                None
            },
            primary == Some(n),
        )
        .then_some(n)
    })
}

// A reversible ease-in/out keeps the dialog anchored, even on a quick Escape.
fn approach(value: &mut f32, show: bool, dt: f32, reduced: bool) -> f32 {
    *value = if reduced {
        if show {
            1.
        } else {
            0.
        }
    } else {
        (*value + if show { dt / 0.24 } else { -dt / 0.18 }).clamp(0., 1.)
    };
    *value * *value * (3. - 2. * *value)
}

#[test]
fn reversible_motion_respects_reduced_motion() {
    let mut x = 0.;
    let mid = approach(&mut x, true, 0.12, false);
    assert!((mid - 0.5).abs() < 0.001);
    assert!(approach(&mut x, false, 0.04, false) < mid);
    assert_eq!(approach(&mut x, true, 0., true), 1.);
    assert_eq!(approach(&mut x, false, 0., true), 0.);
}

impl Desk {
    pub(crate) fn youtube_dialog(&mut self, ctx: &mut Context) {
        let opening = self.youtube.picker;
        if !opening && self.youtube.motion <= 0. {
            // While syncing in the background, show a sleek non-blocking corner pill
            // with a mini Nokia ladder so the user can listen & browse freely!
            if self.youtube.busy && self.youtube.auth_url.is_none() {
                self.youtube_sync_pill(ctx);
            }
            return;
        }
        let reduced = ctx.theme.reduce_motion;
        let dt = ctx.dt.clamp(0., 0.05);
        let t = approach(&mut self.youtube.motion, opening, dt, reduced);
        if t == 0. && !opening {
            return;
        }
        if t < 1. || !opening {
            ctx.request_repaint();
        }
        let screen = ctx.screen;
        let height = if self.youtube.library.credentials.is_some() || self.youtube.busy {
            520.
        } else {
            430.
        };
        let area = Rect::from_center_size(
            screen.center() + vec2(0., 12. * (1. - t)),
            vec2(
                (screen.width() - 36.).min(580.),
                (screen.height() - 48.).min(height),
            ),
        );
        let layer = ctx.layer(Id::new("sync-scrim"), Order::Modal);
        ctx.interact(Id::new("sync-block"), screen, screen, layer, Sense::Click);
        let mut p = ctx.painter(layer, screen);
        if t > 0.01 {
            p.blur(screen, 0., 5. * t);
        }
        p.fill(
            screen,
            0.,
            css::active().ink.unwrap_or(Color::BLACK).fade(0.48 * t),
        );
        ctx.clear_focus_list();
        let mut close = opening && (ctx.pressed_outside(area) || ctx.input.take_key(Key::Escape));
        Panel::new("sync-picker", area)
            .presence(t)
            .order(Order::Popup)
            .padding(0.)
            .corner(24.)
            .show(ctx, |ui| {
                ui.enabled = opening && t > 0.40;
                if css::active().panel == Some(POCKET_PANEL) {
                    let mut p = ui.painter();
                    p.gradient(
                        area,
                        24.,
                        spotify::panel_color().lerp(accent_color(), 0.14).fade(0.96),
                        spotify::panel_color().fade(0.97),
                        vec2(0.35, 1.),
                    );
                    p.stroke(area.shrink(0.5), 24., 1., Color::white(0.42));
                } else {
                    ui.painter()
                        .fill(area, 24., spotify::panel_color().fade(0.94));
                }
                let show_back = self.youtube.mixer.is_some()
                    || self.youtube.busy
                    || !self.youtube.message.is_empty();
                if show_back {
                    if pill(
                        ui,
                        "yt-back",
                        sub(area, 14., 14., 38., 38.),
                        "",
                        Some(Icon::ChevronLeft),
                        false,
                    ) {
                        self.youtube.cancel_sign_in();
                    }
                }
                let title_x = if show_back { 56. } else { 22. };
                text(
                    ui,
                    sub(area, title_x, 14., area.width() - title_x - 110., 37.),
                    if self.youtube.mixer.is_some() {
                        "Mix two playlists"
                    } else {
                        "Sync YouTube"
                    },
                    22.,
                    Weight::Bold,
                    text_color(),
                );
                close |= pill(
                    ui,
                    "close-sync",
                    sub(area, area.width() - 106., 12., 84., 40.),
                    "Done",
                    None,
                    false,
                );
                let body = sub(area, 22., 64., area.width() - 44., area.height() - 80.);
                ui.in_rect("song-picker", body, |ui| {
                    ScrollArea::new().show(ui, |ui| self.youtube_options(ui));
                });
            });
        if close {
            self.youtube.mixer = None;
            self.youtube.picker = false;
            self.youtube.confirm = false;
            ctx.request_repaint();
        }
    }
    fn youtube_sync_pill(&mut self, ctx: &mut Context) {
        let screen = ctx.screen;
        let pw = 252.;
        let ph = 42.;
        let pill_rect = Rect::from_min_size(
            vec2(screen.right() - pw - 18., screen.bottom() - ph - 98.),
            vec2(pw, ph),
        );
        let bars = 8usize;
        let progress = self.youtube.progress.unwrap_or_default();
        let lit = progress.percent as usize * bars / 100;
        let gap = 3.;
        let bw = 5.;
        let label = if self.youtube.progress.is_some() {
            format!("{}% · {} found", progress.percent, progress.matches)
        } else {
            "Checking YouTube…".into()
        };
        let mut clicked = false;
        Panel::new("yt-sync-pill", pill_rect)
            .order(Order::Popup)
            .padding(0.)
            .corner(14.)
            .show(ctx, |ui| {
                let (r, _) = hit(ui, "yt-sync-pill-hit", pill_rect, &label);
                clicked = r.clicked();
                let mut p = ui.painter();
                p.fill(pill_rect, 14., spotify::panel_color().fade(0.95));
                p.stroke(pill_rect.shrink(0.5), 14., 1., accent_color().fade(0.5));
                let baseline = pill_rect.center().y + 10.;
                for i in 0..bars {
                    let bh = (5. + 15. * (i as f32 / (bars - 1) as f32)).round();
                    let bx = pill_rect.left() + 12. + i as f32 * (bw + gap);
                    let br = Rect::from_min_size(vec2(bx, baseline - bh), vec2(bw, bh));
                    p.fill(
                        br,
                        1.,
                        if i < lit {
                            accent_color()
                        } else {
                            Color::white(0.14)
                        },
                    );
                }
                drop(p);
                let tx = pill_rect.left() + 12. + bars as f32 * (bw + gap) + 8.;
                text(
                    ui,
                    Rect::from_min_size(
                        vec2(tx, pill_rect.top()),
                        vec2((pill_rect.right() - tx - 10.).max(40.), ph),
                    ),
                    &label,
                    12.5,
                    Weight::Semibold,
                    text_color(),
                );
            });
        if clicked {
            self.youtube.picker = true;
        }
        ctx.request_repaint();
    }

    fn sync_meter(&self, ui: &mut Ui) {
        if !self.youtube.busy {
            return;
        }
        let Some(progress) = self.youtube.progress else {
            return;
        };
        let meter = row(ui, 44.);
        surface(ui, meter, 10., 0.);
        let bars = 12usize;
        let lit = progress.percent as usize * bars / 100;
        let bar_area_w = (meter.width() - 156.).max(120.);
        let gap = 6.;
        let bw = ((bar_area_w - gap * (bars - 1) as f32) / bars as f32).max(6.);
        let mut paint = ui.painter();
        let baseline = meter.center().y + 14.;
        for i in 0..bars {
            // Classic Nokia 3310 volume ladder: sharp rectangular rising blocks in app accent.
            let bh = (5. + 23. * (i as f32 / (bars - 1) as f32)).round();
            let bx = meter.left() + 14. + i as f32 * (bw + gap);
            let by = baseline - bh;
            let r = Rect::from_min_size(vec2(bx, by), vec2(bw, bh));
            if i < lit {
                paint.fill(r, 1., accent_color());
                paint.stroke(r.shrink(0.5), 1., 1., Color::white(0.28));
            } else {
                paint.fill(r, 1., Color::white(0.08));
                paint.stroke(r.shrink(0.5), 1., 1., accent_color().fade(0.22));
            }
        }
        drop(paint);
        let label = format!("{}% · {} found", progress.percent, progress.matches);
        right(
            ui,
            sub(meter, meter.width() - 134., 0., 120., 44.),
            &label,
            13.,
            Weight::Bold,
            accent_color(),
        );
    }

    fn youtube_link(&mut self, ui: &mut Ui) {
        let b = row(ui, 38.);
        let width = (b.width() - 180.).max(70.);
        let input = ui.in_rect("yt-link", sub(b, 0., 2., width, 34.), |ui| {
            ui.add(
                TextEdit::new(&mut self.youtube.link)
                    .hint("YouTube playlist link")
                    .width(width),
            )
        });
        self.v.editing |= input.focused;
        let paste = pill(
            ui,
            "yt-paste",
            sub(b, width + 6., 0., 66., 38.),
            "Paste",
            None,
            false,
        );
        if paste {
            if let Some(link) = ui.ctx.clipboard_text().filter(|s| !s.trim().is_empty()) {
                self.youtube.link = link.trim().to_owned();
            } else {
                self.youtube.message = "Click the link field and press Ctrl+V to paste.".into();
                return;
            }
        }
        if input.changed {
            self.youtube.message.clear();
        }
        let submit = pill(
            ui,
            "yt-find",
            sub(b, width + 78., 0., 102., 38.),
            "Find songs",
            None,
            true,
        );
        if submit || (input.focused && ui.ctx.input.take_key(Key::Enter)) {
            if let Some(id) = google::playlist_id(&self.youtube.link) {
                self.youtube.start(&self.jobs, Task::Import(id));
            } else {
                self.youtube.message =
                    "Paste a YouTube or YouTube Music link containing list=…".into();
            }
        }
        setting_hint(
            ui,
            "Preview Spotify matches before adding a playlist to Echofern.",
        );
    }

    fn review_option(
        &mut self,
        ui: &mut Ui,
        b: Rect,
        id: &str,
        i: usize,
        source: &Entry,
        t: &Track,
        draft: bool,
    ) {
        surface(ui, b, 11., 0.);
        let w = (b.width() - if draft { 100. } else { 186. }).max(12.);
        if !draft
            && pill(
                ui,
                ("yt-lookup", i),
                sub(b, b.width() - 168., 6., 84., 37.),
                "Search",
                None,
                false,
            )
        {
            self.go(Route::Search(
                matching::query(source).unwrap_or_else(|| source.title.clone()),
            ));
        }
        text(
            ui,
            sub(b, 12., 3., w, 22.),
            &source.title,
            14.,
            Weight::Semibold,
            text_color(),
        );
        text(
            ui,
            sub(b, 12., 24., w, 21.),
            &format!("Try {} · {}", t.title, t.artist_names),
            12.,
            Weight::Medium,
            accent_color(),
        );
        if pill(
            ui,
            ("yt-use", id, i),
            sub(b, b.width() - 76., 6., 66., 37.),
            "Use",
            None,
            true,
        ) {
            if draft {
                if let Some((_, d)) = &mut self.youtube.draft {
                    if let Some(list) = Arc::make_mut(d).synced.get_mut(id) {
                        if list.accept(i).is_ok() {
                            self.youtube.message = format!(
                                "{} playable · {} unmatched",
                                list.tracks.len(),
                                list.missing()
                            );
                        }
                    }
                }
            } else {
                self.youtube
                    .start(&self.jobs, Task::Accept(id.to_owned(), i));
            }
        }
    }

    fn youtube_preview(&mut self, ui: &mut Ui, id: &str, draft: &Arc<Library>) {
        let Some(list) = draft.playlists.iter().find(|p| p.id == id) else {
            return;
        };
        let Some(s) = draft.synced.get(id) else {
            return;
        };
        let title = row(ui, 30.);
        text(ui, title, &list.title, 19., Weight::Bold, text_color());
        let count = s.tracks.len();
        let pending = if self.youtube.busy {
            "checking"
        } else {
            "unmatched"
        };
        if self.youtube.busy {
            setting_hint(ui, &format!("{count} playable · {} {pending}", s.missing()));
        } else {
            para(ui, &self.youtube.message);
        }
        if !self.youtube.busy {
            let add = if self.youtube.library.synced.contains_key(id) {
                "Update playlist"
            } else {
                "Add to library"
            };
            let action = if count > 0 {
                buttons(ui, &[add, "Discard"], Some(0))
            } else {
                buttons(ui, &["Try another link"], None).map(|_| 1)
            };
            match action {
                Some(0) => {
                    self.youtube
                        .start(&self.jobs, Task::Add(id.to_owned(), draft.clone()));
                    self.youtube.link.clear();
                    self.youtube.picker = false;
                    self.go(Route::YouTube(format!("{PREFIX}{id}")));
                    return;
                }
                Some(1) => {
                    self.youtube.draft = None;
                    self.youtube.message.clear();
                    return;
                }
                _ => {}
            }
        } else {
            self.sync_meter(ui);
        }
        if s.sources.is_empty() {
            para(
                ui,
                "No accessible music tracks were found in this playlist.",
            );
        }
        for (i, (entry, index)) in s.sources.iter().enumerate() {
            let b = row(ui, 49.);
            if !b.intersects(&ui.clip) {
                continue;
            }
            if !self.youtube.busy && index.is_none() {
                if let Some(t) = s.suggestions.get(&i) {
                    self.review_option(ui, b, id, i, entry, t, true);
                    continue;
                }
            }
            let track = index.and_then(|n| s.tracks.get(n));
            let (title, by) = track.map_or((entry.title.as_str(), pending), |t| {
                (t.title.as_str(), t.artist_names.as_str())
            });
            surface(ui, b, 11., 0.);
            let w = (b.width() - 76.).max(20.);
            text(
                ui,
                sub(b, 12., 3., w, 22.),
                title,
                14.,
                Weight::Semibold,
                text_color(),
            );
            text(
                ui,
                sub(b, 12., 24., w, 20.),
                by,
                12.,
                Weight::Medium,
                muted_color(),
            );
            if let Some(n) = index {
                if pill(
                    ui,
                    ("yt-audition", i),
                    sub(b, b.width() - 48., 6., 38., 37.),
                    "",
                    Some(Icon::Play),
                    false,
                ) {
                    self.play_index(
                        &list.title,
                        &format!("{PREFIX}{id}"),
                        &s.tracks,
                        *n,
                        ui.ctx.time,
                    );
                }
            }
        }
    }

    fn youtube_mix(&mut self, ui: &mut Ui, lib: &Library) {
        let mut choices: Vec<_> = lib
            .playlists
            .iter()
            .filter_map(|p| {
                let songs = &lib.synced.get(&p.id)?.tracks;
                (!songs.is_empty()).then_some((&p.id, &p.title, songs))
            })
            .collect();
        for page in self.pages.values() {
            if let Page::List(p) = page.as_ref() {
                if !p.tracks.is_empty()
                    && (p.uri.starts_with("spotify:playlist:") || p.uri == LIKED)
                {
                    choices.push((&p.uri, &p.title, &p.tracks));
                }
            }
        }
        choices.sort_by_key(|(id, name, _)| (*name, *id));
        choices.dedup_by_key(|(id, _, _)| *id);
        let mixer = self.youtube.mixer.as_mut().unwrap();
        mixer.ids.retain(|id| choices.iter().any(|c| c.0 == id));
        para(ui,"Pick two lists to alternate songs. Shared tracks play once. Open a Spotify playlist first to include it here.");
        let b = row(ui, 38.);
        let r = ui.in_rect("mix-name", b, |ui| {
            ui.add(
                TextEdit::new(&mut mixer.name)
                    .hint("Mix name (optional)")
                    .width(b.width()),
            )
        });
        self.v.editing |= r.focused;
        if let [a, b] = mixer.ids.as_slice() {
            let get = |id: &String| {
                let (_, title, songs) = choices.iter().find(|c| c.0 == id).unwrap();
                (title.as_str(), songs.as_slice())
            };
            match buttons(ui, &["Create mix", "Cancel"], Some(0)) {
                Some(0) => {
                    match mix::blend(lib, [get(a), get(b)], &mixer.name) {
                        Ok((id, draft)) => {
                            self.youtube.mixer = None;
                            self.youtube.start(&self.jobs, Task::Add(id.clone(), draft));
                            self.youtube.picker = false;
                            self.go(Route::YouTube(format!("{PREFIX}{id}")));
                        }
                        Err(error) => setting_hint(ui, error),
                    }
                    return;
                }
                Some(1) => {
                    self.youtube.mixer = None;
                    return;
                }
                _ => {}
            }
        } else if buttons(ui, &["Cancel"], None).is_some() {
            self.youtube.mixer = None;
            return;
        }
        if choices.len() < 2 {
            setting_hint(ui, "Sync or open another playlist to make a mix.");
        }
        for (id, name, tracks) in choices {
            let b = row(ui, 60.);
            let selected = mixer.ids.iter().position(|v| v == id);
            surface(ui, b, 13., 0.);
            let w = b.width() - 132.;
            text(
                ui,
                sub(b, 12., 6., w, 24.),
                name,
                15.,
                Weight::Semibold,
                text_color(),
            );
            text(
                ui,
                sub(b, 12., 30., w, 22.),
                &format!("{} songs", tracks.len()),
                13.,
                Weight::Medium,
                muted_color(),
            );
            if (selected.is_some() || mixer.ids.len() < 2)
                && pill(
                    ui,
                    ("mix-choice", id),
                    sub(b, b.width() - 105., 11., 93., 38.),
                    match selected {
                        Some(0) => "First",
                        Some(_) => "Second",
                        None => "Select",
                    },
                    None,
                    selected.is_some(),
                )
            {
                if let Some(n) = selected {
                    mixer.ids.remove(n);
                } else {
                    mixer.ids.push(id.clone());
                }
            }
        }
    }

    fn youtube_options(&mut self, ui: &mut Ui) {
        let lib = self.youtube.library.clone();
        ui.spacing = 10.;
        if self.youtube.mixer.is_some() {
            return self.youtube_mix(ui, &lib);
        }
        if let Some((id, draft)) = self.youtube.draft.clone() {
            self.youtube_preview(ui, &id, &draft);
            return;
        }
        let label = if lib.paused {
            "Auto-sync off"
        } else {
            "Auto-sync on"
        };
        let a = row(ui, 44.);
        let (r, hover) = hit(ui, "yt-auto", a, label);
        let t = ui
            .ctx
            .animate_bool(r.id.with("on"), !lib.paused, Tuning::SNAP);
        let track = sub(a, a.width() - 54., 10., 46., 24.);
        let mut paint = ui.painter();
        paint.fill(a, 12., Color::white(0.04 + 0.08 * hover));
        paint.fill(track, 12., muted_color().fade(0.25).lerp(accent_color(), t));
        paint.fill(
            sub(track, 3. + 22. * t, 3., 18., 18.),
            9.,
            WHITE.lerp(ink_color(), t),
        );
        paint.icon(
            vec2(a.left() + 20., a.center().y),
            20.,
            Icon::Repeat,
            text_color(),
        );
        text(
            ui,
            sub(a, 39., 0., 111., 44.),
            label,
            14.,
            Weight::Semibold,
            text_color(),
        );
        if a.width() > 376. {
            text(
                ui,
                sub(a, 153., 0., a.width() - 213., 44.),
                "Every 15 minutes while open",
                13.,
                Weight::Medium,
                muted_color(),
            );
        }
        if r.clicked() && !self.youtube.busy {
            self.youtube.start(&self.jobs, Task::Toggle);
        }
        if lib.credentials.is_none() {
            let card = row(ui, 90.);
            surface(ui, card, 18., 0.);
            let mut paint = ui.painter();
            stereo(&mut paint, sub(card, 9., 21., 78., 48.));
            drop(paint);
            text(
                ui,
                sub(card, 98., 13., card.width() - 106., 34.),
                "Your playlists, here",
                21.,
                Weight::Bold,
                text_color(),
            );
            text(
                ui,
                sub(card, 98., 47., card.width() - 106., 26.),
                "Read-only YouTube connection",
                14.,
                Weight::Medium,
                muted_color(),
            );
            para(ui, "Pick your playlists. Only matched Spotify songs appear in your library. Your originals stay unchanged.");
            if self.youtube.busy {
                setting_hint(ui, &self.youtube.message);
                self.sync_meter(ui);
                let actions = row(ui, 40.);
                let half = (actions.width() - 8.) / 2.;
                if let Some(url) = self.youtube.auth_url.clone() {
                    if pill(
                        ui,
                        "yt-copy-link",
                        sub(actions, 0., 0., half, 40.),
                        "Copy link",
                        Some(Icon::Copy),
                        true,
                    ) {
                        ui.ctx.copy_text(url);
                        ui.ctx
                            .toast(Some(Icon::Check), "Google sign-in link copied");
                    }
                    if pill(
                        ui,
                        "yt-cancel-auth",
                        sub(actions, half + 8., 0., half, 40.),
                        "Back",
                        Some(Icon::ChevronLeft),
                        false,
                    ) {
                        self.youtube.cancel_sign_in();
                    }
                } else if pill(
                    ui,
                    "yt-cancel-auth",
                    actions,
                    "Back",
                    Some(Icon::ChevronLeft),
                    false,
                ) {
                    self.youtube.cancel_sign_in();
                }
                return;
            }
            let connect = row(ui, 46.);
            if pill(
                ui,
                "yt-connect",
                connect,
                "Continue with Google",
                Some(Icon::Desktop),
                true,
            ) {
                self.youtube.start(&self.jobs, Task::Connect);
            }
            setting_hint(ui, &self.youtube.message);
            self.sync_meter(ui);
            return;
        }
        if !self.youtube.busy {
            if self.youtube.confirm {
                para(
                    ui,
                    "Disconnect YouTube and erase all local YouTube copies for this profile? To revoke Google's permission, use your Google Account connections.",
                );
                match buttons(ui, &["Cancel", "Disconnect"], None) {
                    Some(1) => self.youtube.start(&self.jobs, Task::Disconnect),
                    Some(0) => self.youtube.confirm = false,
                    _ => (),
                }
            } else {
                match buttons(ui, &["Refresh all", "Reconnect", "Disconnect"], Some(0)) {
                    Some(0) => {
                        self.youtube.start(&self.jobs, Task::Refresh);
                        self.youtube.picker = false;
                        self.go(Route::YouTube(format!("{PREFIX}{ALL}")));
                    }
                    Some(1) => self.youtube.start(&self.jobs, Task::Connect),
                    Some(2) => self.youtube.confirm = true,
                    _ => (),
                }
            }
        }
        setting_hint(ui, &self.youtube.message);
        self.sync_meter(ui);
        if (!self.youtube.busy || self.youtube.silent) && !self.youtube.confirm {
            self.youtube_link(ui);
        }
        let any = lib.synced.values().any(|s| !s.tracks.is_empty());
        let actions: &[&str] = match (any, self.youtube.busy || self.youtube.confirm) {
            (true, false) => &["View all songs", "Mix two playlists"],
            (true, true) => &["View all songs"],
            (false, false) => &["Mix two playlists"],
            _ => &[],
        };
        if !actions.is_empty() {
            if let Some(n) = buttons(ui, actions, None) {
                if actions[n] == "View all songs" {
                    self.youtube.picker = false;
                    self.go(Route::YouTube(format!("{PREFIX}{ALL}")));
                } else {
                    self.youtube.mixer = Some(Default::default());
                }
            }
        }
        if lib.playlists.is_empty() {
            para(
                ui,
                "No playlists found. Check the channel you signed in with.",
            );
        }
        for list in &lib.playlists {
            let b = row(ui, 72.);
            let saved = lib.synced.get(&list.id);
            let w = if saved.is_some() && !is_mix(&list.id) {
                172.
            } else {
                94.
            };
            let x = (b.width() - w - 10.).max(10.);
            surface(ui, b, 15., 0.);
            let name = sub(b, 16., 9., (x - 23.).max(10.), 29.);
            text(ui, name, &list.title, 16., Weight::Semibold, text_color());
            let info = saved.map_or_else(
                || {
                    if self.youtube.busy {
                        "Checking YouTube…".to_owned()
                    } else {
                        "Ready to sync".to_owned()
                    }
                },
                |s| {
                    if is_mix(&list.id) {
                        format!("Local mix · {} songs", s.tracks.len())
                    } else if self.youtube.busy {
                        format!("{} playable so far", s.tracks.len())
                    } else {
                        format!("{} playable  ·  {} unmatched", s.tracks.len(), s.missing())
                    }
                },
            );
            text(
                ui,
                sub(b, 16., 37., name.width(), 23.),
                &info,
                13.,
                Weight::Medium,
                muted_color(),
            );
            if saved.is_some()
                && pill(
                    ui,
                    ("yt-open", &list.id),
                    sub(b, x, 18., 75., 36.),
                    "Open",
                    None,
                    true,
                )
            {
                self.youtube.picker = false;
                self.go(Route::YouTube(format!("{PREFIX}{}", list.id)));
            }
            if !self.youtube.busy
                && !is_mix(&list.id)
                && pill(
                    ui,
                    ("yt-sync", &list.id),
                    sub(b, b.width() - 98., 18., 86., 36.),
                    "Refresh",
                    None,
                    saved.is_none(),
                )
            {
                self.youtube.start(&self.jobs, Task::Sync(list.id.clone()));
                self.youtube.picker = false;
                self.go(Route::YouTube(format!("{PREFIX}{}", list.id)));
            }
        }
    }

    pub(crate) fn youtube_page(&mut self, ui: &mut Ui, key: &str) {
        let lib = self.youtube.library.clone();
        let id = key.strip_prefix(PREFIX).unwrap_or(key);
        ui.spacing = 10.;
        if id == ALL {
            page_title(ui, "YouTube songs");
            let songs = self.youtube.all_songs();
            let n = songs.len();
            setting_hint(ui, &format!("{n} playable songs · Your Library"));
            if self.youtube.busy {
                setting_hint(ui, &self.youtube.message);
                self.sync_meter(ui);
            } else {
                setting_hint(ui, &self.youtube.message);
            }
            let actions: &[&str] = if n > 0 {
                &["Play", "YT Sync"]
            } else {
                &["YT Sync"]
            };
            match buttons(ui, actions, Some(0)) {
                Some(0) if n > 0 => self.play_index("YouTube songs", key, &songs, 0, ui.ctx.time),
                Some(_) => self.youtube.picker = true,
                None => {}
            }
            if n > 0 {
                self.rows(
                    ui,
                    library::Rows {
                        name: "YouTube songs",
                        uri: key,
                        tracks: &songs,
                        order: None,
                        own: None,
                        limit: usize::MAX,
                        art: ui.available_width() >= pages::TIGHT,
                    },
                );
            } else if !self.youtube.busy {
                para(
                    ui,
                    "Open YT Sync to review individual lists and unmatched songs.",
                );
            }
            return;
        }
        if let (Some(list), Some(s)) = (
            lib.playlists.iter().find(|p| p.id == id),
            lib.synced.get(id),
        ) {
            let uri = format!("{PREFIX}{id}");
            page_title(ui, &list.title);
            if !is_mix(id)
                && css::active().panel == Some(POCKET_PANEL)
                && ui.available().width() > 310.
            {
                tape_banner(ui, s.tracks.len());
            }
            let head = row(ui, 38.);
            if !s.tracks.is_empty()
                && pill(
                    ui,
                    "yt-play",
                    sub(head, 0., 0., 104., 38.),
                    "Play",
                    Some(Icon::Play),
                    true,
                )
            {
                self.play_index(&list.title, &uri, &s.tracks, 0, ui.ctx.time)
            }
            if !self.youtube.busy && head.width() >= 350. {
                if !is_mix(id)
                    && pill(
                        ui,
                        "refresh",
                        sub(head, 114., 0., 112., 38.),
                        "Refresh",
                        Some(Icon::Repeat),
                        false,
                    )
                {
                    self.youtube.start(&self.jobs, Task::Sync(id.to_string()));
                }
                if pill(
                    ui,
                    "remove",
                    sub(head, head.width() - 120., 0., 120., 38.),
                    "Remove copy",
                    None,
                    false,
                ) {
                    self.youtube.start(&self.jobs, Task::Forget(id.to_string()));
                }
            }
            if !self.youtube.busy && head.width() < 350. {
                match if is_mix(id) {
                    buttons(ui, &["Remove copy"], None).map(|_| 1)
                } else {
                    buttons(ui, &["Refresh", "Remove copy"], None)
                } {
                    Some(0) => self.youtube.start(&self.jobs, Task::Sync(id.to_string())),
                    Some(1) => self.youtube.start(&self.jobs, Task::Forget(id.to_string())),
                    _ => {}
                }
            }
            if self.youtube.busy {
                setting_hint(ui, &self.youtube.message);
                self.sync_meter(ui);
            }
            if !self.youtube.busy && s.missing() > 0 {
                let label = if self.youtube.show_missing {
                    "Hide unmatched".to_string()
                } else {
                    format!("Review {} unmatched", s.missing())
                };
                if buttons(ui, &[&label], None).is_some() {
                    self.youtube.show_missing = !self.youtube.show_missing;
                }
                if self.youtube.show_missing {
                    for (i, (entry, _)) in s
                        .sources
                        .iter()
                        .enumerate()
                        .filter(|(_, (_, n))| n.is_none())
                    {
                        if let Some(t) = s.suggestions.get(&i) {
                            let r = row(ui, 49.);
                            if r.intersects(&ui.clip) {
                                self.review_option(ui, r, id, i, entry, t, false);
                            }
                            continue;
                        }
                        let b = row(ui, 40.);
                        if !b.intersects(&ui.clip) {
                            continue;
                        }
                        text(
                            ui,
                            sub(b, 0., 0., b.width() - 96., 40.),
                            &entry.title,
                            14.,
                            Weight::Medium,
                            text_color(),
                        );
                        if pill(
                            ui,
                            ("yt-lookup", i),
                            sub(b, b.width() - 88., 2., 88., 36.),
                            "Search",
                            None,
                            false,
                        ) {
                            self.go(Route::Search(
                                matching::query(entry).unwrap_or_else(|| entry.title.clone()),
                            ));
                        }
                    }
                }
            }
            if !s.tracks.is_empty() {
                self.rows(
                    ui,
                    library::Rows {
                        name: &list.title,
                        uri: &uri,
                        tracks: &s.tracks,
                        order: None,
                        own: None,
                        limit: usize::MAX,
                        art: ui.available_width() >= pages::TIGHT,
                    },
                );
            } else if !self.youtube.busy {
                para(ui, "No playable songs matched yet.")
            }
        } else if self.youtube.busy {
            page_title(ui, "YouTube songs");
            setting_hint(ui, &self.youtube.message);
            self.sync_meter(ui);
        } else if buttons(ui, &["Back to library"], None).is_some() {
            self.go(Route::library())
        }
    }
}
