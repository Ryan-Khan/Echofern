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
                    "Sync" => Some(Icon::Repeat),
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
        let height =
            if self.youtube.library.credentials.is_some() || self.youtube.busy {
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
                let show_back = self.youtube.busy || !self.youtube.message.is_empty();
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
                    "Sync YouTube",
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
        let frac = self
            .youtube
            .progress
            .map(|(d, t)| (d as f32 / t.max(1) as f32).clamp(0., 1.))
            .unwrap_or(0.);
        let lit = (frac * bars as f32).ceil() as usize;
        let gap = 3.;
        let bw = 5.;
        let label = match (self.youtube.progress, self.youtube.eta_label()) {
            (Some((d, t)), Some(eta)) => {
                let pct = ((d as f32 / t.max(1) as f32) * 100.).round() as u32;
                format!("Syncing {pct}% · {eta}")
            }
            (Some((d, t)), None) => {
                let pct = ((d as f32 / t.max(1) as f32) * 100.).round() as u32;
                format!("Syncing {pct}%")
            }
            _ => "Syncing YouTube…".into(),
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
                    p.fill(br, 1., if i < lit { accent_color() } else { Color::white(0.14) });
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
        let Some((done, total)) = self.youtube.progress else {
            return;
        };
        let frac = (done as f32 / total.max(1) as f32).clamp(0., 1.);
        let meter = row(ui, 44.);
        surface(ui, meter, 10., 0.);
        let bars = 12usize;
        let lit = (frac * bars as f32).ceil() as usize;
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
        let pct = (frac * 100.).round() as u32;
        let eta = self
            .youtube
            .eta_label()
            .map(|e| format!("{pct}% · {e}"))
            .unwrap_or_else(|| format!("{pct}%"));
        right(
            ui,
            sub(meter, meter.width() - 134., 0., 120., 44.),
            &eta,
            13.,
            Weight::Bold,
            accent_color(),
        );
    }

    fn youtube_options(&mut self, ui: &mut Ui) {
        let lib = self.youtube.library.clone();
        ui.spacing = 10.;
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
                        ui.ctx.toast(Some(Icon::Check), "Google sign-in link copied");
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
                match buttons(ui, &["Sync now", "Reconnect", "Disconnect"], Some(0)) {
                    Some(0) => {
                        self.youtube.start(&self.jobs, Task::Refresh);
                        // Auto-minimize so the user can keep browsing & listening freely!
                        self.youtube.picker = false;
                    }
                    Some(1) => self.youtube.start(&self.jobs, Task::Connect),
                    Some(2) => self.youtube.confirm = true,
                    _ => (),
                }
            }
        }
        setting_hint(ui, &self.youtube.message);
        self.sync_meter(ui);
        setting_hint(ui, "Sync now checks your playlists and Liked Music. For a playlist saved from another channel, copy its YouTube link first.");
        if !self.youtube.busy && !self.youtube.confirm
            && buttons(ui, &["Paste playlist link"], None) == Some(0)
        {
            if let Some(id) = ui.ctx.clipboard_text().as_deref().and_then(google::playlist_id) {
                self.youtube.start(&self.jobs, Task::Import(id));
                self.youtube.picker = false;
            } else {
                self.youtube.message = "Copy a YouTube playlist link, then try again.".into();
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
            let w = if saved.is_some() { 172. } else { 94. };
            let x = (b.width() - w - 10.).max(10.);
            surface(ui, b, 15., 0.);
            let name = sub(b, 16., 9., (x - 23.).max(10.), 29.);
            text(ui, name, &list.title, 16., Weight::Semibold, text_color());
            let info = saved.map_or_else(
                || "YouTube".to_owned(),
                |s| format!("{} matched  ·  {} unmatched", s.tracks.len(), s.missing()),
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
                && pill(
                    ui,
                    ("yt-sync", &list.id),
                    sub(b, b.width() - 98., 18., 86., 36.),
                    "Sync",
                    None,
                    saved.is_none(),
                )
            {
                self.youtube.start(&self.jobs, Task::Sync(list.id.clone()))
            }
        }
    }

    pub(crate) fn youtube_page(&mut self, ui: &mut Ui, key: &str) {
        let lib = self.youtube.library.clone();
        let id = key.strip_prefix(PREFIX).unwrap_or(key);
        ui.spacing = 10.;
        if let (Some(list), Some(s)) = (
            lib.playlists.iter().find(|p| p.id == id),
            lib.synced.get(id),
        ) {
            let uri = format!("{PREFIX}{id}");
            page_title(ui, &list.title);
            if css::active().panel == Some(POCKET_PANEL) && ui.available().width() > 310. {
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
                if pill(
                    ui,
                    "refresh",
                    sub(head, 114., 0., 104., 38.),
                    "Sync",
                    Some(Icon::Repeat),
                    false,
                ) {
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
                match buttons(ui, &["Sync", "Remove copy"], None) {
                    Some(0) => self.youtube.start(&self.jobs, Task::Sync(id.to_string())),
                    Some(1) => self.youtube.start(&self.jobs, Task::Forget(id.to_string())),
                    _ => {}
                }
            }
            if self.youtube.busy {
                setting_hint(ui, &self.youtube.message);
        self.sync_meter(ui);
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
            } else {
                para(ui, "No playable songs matched yet.")
            }
        } else if buttons(ui, &["Back to library"], None).is_some() {
            self.go(Route::library())
        }
    }
}
