package io.github.ryankhan.echofern;

import android.app.*;
import android.content.*;
import android.content.res.ColorStateList;
import android.graphics.*;
import android.graphics.drawable.*;
import android.net.Uri;
import android.os.*;
import android.text.*;
import android.view.*;
import android.view.inputmethod.EditorInfo;
import android.widget.*;
import java.io.*;
import java.util.*;
import java.util.concurrent.*;

public final class Home extends Activity {
    // Palettes matching desktop Echofern themes (Studio 95 blue default, Pine Bay, Sunset FM)
    private static final int[] SKY    = {0xff0f356e, 0xff084843, 0xff7b2826};
    private static final int[] MID    = {0xff14608f, 0xff195e4c, 0xffa84331};
    private static final int[] SEA    = {0xff1094b7, 0xff34764f, 0xffd36d3c};
    private static final int[] ACCENT = {0xff8ceaff, 0xffb8f4aa, 0xffffd898};
    private static final int[] INK    = {0xff092340, 0xff0d3027, 0xff472323};
    private static final int[] GLASS  = {0xff0d2f56, 0xff0f3d33, 0xff522121};
    private static final String[] THEMES = {"Studio 95", "Pine Bay", "Sunset FM"};

    // Tab identifiers (Apple Music mobile structure)
    private static final int TAB_HOME = 0;
    private static final int TAB_SEARCH = 1;
    private static final int TAB_LIBRARY = 2;
    private static final int TAB_LOCAL = 3;

    // Filter pills on Home
    private static final String[] HOME_FILTERS = {"All", "Music", "Favorites", "Recent"};

    private final Paint ambientBrush = new Paint();
    private final Rect ambientRect = new Rect();
    private final Map<String, Bitmap> art = new HashMap<>();
    private final ExecutorService ioPool = Executors.newFixedThreadPool(3);
    private SpotifySync spotify;
    private YtSync ytSync;
    private GoogleMusic google;
    private Updates updates;
    private SpotifyPlayer streaming;
    private AlertDialog playlistDialog;
    private boolean syncing;
    private volatile int syncGeneration;
    private long nextGoogleCheck;
    private static final long SYNC_INTERVAL = 15 * 60_000L;
    private final Runnable checkGoogle = new Runnable() {
        public void run() {
            if (google.connected() && !ytSync.paused && !syncing && !google.busy()
                    && SystemClock.elapsedRealtime() >= nextGoogleCheck) {
                nextGoogleCheck = SystemClock.elapsedRealtime() + SYNC_INTERVAL;
                google.authorize(false, token -> syncLists(token, null, null, null, false));
            }
            handler.postDelayed(this, 30_000);
        }
    };

    private void notice(String message) {
        Toast.makeText(this, message, Toast.LENGTH_LONG).show();
    }
    private List<SpotifySync.TrackItem> catalogResults = new ArrayList<>();
    private boolean catalogSearching = false;
    private final ExecutorService searchPool = Executors.newFixedThreadPool(2);
    private final Map<String,List<SpotifySync.TrackItem>> recentCatalog = new LinkedHashMap<>();
    private LinearLayout results;
    private int queryGeneration;
    private Future<?> pendingCatalog;
    private final Runnable searchNow = () -> {
        if (this.activeTab == TAB_SEARCH) runSpotifyCatalogSearch(this.searchQuery);
    };
    private String catalogMessage = "";
    private Player player;
    private Intent pendingFiles;
    private int theme = 0;
    private boolean seaGlass = false;
    private int activeTab = TAB_HOME;
    private int homeFilter = 0;
    private String searchQuery = "";
    private boolean localHeartsOnly = false;
    private boolean nowPlayingOpen = false;

    private Typeface pixel;
    private Typeface bodyFont;
    private Typeface bodyMedium;
    private Typeface bodySemiBold;
    private FrameLayout rootFrame;
    private LinearLayout contentContainer;
    private FrameLayout nowPlayingOverlay;

    // Mini player views
    private ImageView miniArt;
    private TextView miniTitle, miniSub;
    private ImageButton miniPlay, miniNext;
    private ProgressBar miniBar;

    // Full Now Playing views
    private ImageView fullArt;
    private TextView fullTitle, fullArtist, fullAlbum, fullElapsed, fullRemaining;
    private ImageButton fullHeart, fullPlay, fullShuffle, fullRepeat;
    private SeekBar fullSeek;

    // Live-updated content views
    private EditText searchInput;
    private TextView localStatus;
    private Button themeChip;

    private final Handler handler = new Handler(Looper.getMainLooper());
    private final ServiceConnection link = new ServiceConnection() {
        public void onServiceConnected(ComponentName name, IBinder binder) {
            player = ((Player.Link) binder).get();
            player.notifyUI = Home.this::refresh;
            if (pendingFiles != null) {
                importFiles(pendingFiles);
                pendingFiles = null;
            }
            refresh();
        }
        public void onServiceDisconnected(ComponentName name) {
            player = null;
            refresh();
        }
    };

    private final Runnable tick = new Runnable() {
        public void run() {
            streaming.tick();
            boolean online = streaming.active();
            if (online || (player != null && player.ready && player.audio != null)) {
                int len = Math.max(1, online ? (int)streaming.track.durationMs : player.audio.getDuration());
                int at = online ? streaming.position() : Math.max(0, Math.min(len, player.audio.getCurrentPosition()));
                if (miniBar != null) {
                    miniBar.setMax(len);
                    miniBar.setProgress(at);
                }
                if (fullSeek != null && !fullSeek.isPressed()) {
                    fullSeek.setMax(len);
                    fullSeek.setProgress(at);
                }
                if (fullElapsed != null) fullElapsed.setText(clock(at));
                if (fullRemaining != null) fullRemaining.setText("-" + clock(Math.max(0, len - at)));
            }
            handler.postDelayed(this, 450);
        }
    };

    private String clock(int ms) {
        int totalSec = Math.max(0, ms) / 1000;
        return String.format(Locale.ROOT, "%d:%02d", totalSec / 60, totalSec % 60);
    }

    protected void onCreate(Bundle b) {
        super.onCreate(b);
        final Thread.UncaughtExceptionHandler prevHandler = Thread.getDefaultUncaughtExceptionHandler();
        Thread.setDefaultUncaughtExceptionHandler((t, e) -> {
            try {
                StringWriter sw = new StringWriter();
                e.printStackTrace(new PrintWriter(sw));
                getSharedPreferences("crash", MODE_PRIVATE).edit().putString("last", sw.toString()).apply();
            } catch (Throwable ignored) {}
            if (prevHandler != null) prevHandler.uncaughtException(t, e);
        });
        pixel = Typeface.createFromAsset(getAssets(), "Monocraft-Bold.otf");
        bodyFont = Typeface.createFromAsset(getAssets(), "SpotifyMixUI-Regular.ttf");
        bodyMedium = Typeface.createFromAsset(getAssets(), "SpotifyMixUI-Bold.ttf");
        bodySemiBold = Typeface.createFromAsset(getAssets(), "SpotifyMixUI-Bold.ttf");
        spotify = new SpotifySync(this);
        ytSync = new YtSync(this);
        google = new GoogleMusic(this, this::notice);
        updates = new Updates(this, ioPool, handler, this::notice);
        streaming = new SpotifyPlayer(this, handler, spotify, this::refresh, this::notice);
        SharedPreferences p = getPreferences(0);
        theme = p.getInt("theme", 0) % THEMES.length;
        seaGlass = p.getBoolean("sea_glass", false);
        buildShell();
        bindService(new Intent(this, Player.class), link, BIND_AUTO_CREATE);
        handleOAuthIntent(getIntent());
    }

    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        handleOAuthIntent(intent);
    }

    private void handleOAuthIntent(Intent intent) {
        if (intent == null || intent.getData() == null) return;
        Uri data = intent.getData();
        if (!"echofern".equals(data.getScheme()) || !"callback".equals(data.getHost())) return;
        intent.setData(null);
        Toast.makeText(this, "Connecting Spotify\u2026", Toast.LENGTH_SHORT).show();
        ioPool.execute(() -> {
            try {
                if (spotify.handleCallback(data)) {
                    spotify.syncLibrary();
                    handler.post(() -> {
                        Toast.makeText(this, "Spotify synced: " + spotify.likedTracks.size() + " liked tracks", Toast.LENGTH_LONG).show();
                        renderActiveTab();
                    });
                }
            } catch (Exception e) {
                String msg = e.getMessage() == null ? "Spotify sign-in failed" : e.getMessage();
                handler.post(() -> Toast.makeText(this, msg, Toast.LENGTH_LONG).show());
            }
        });
    }

    protected void onResume() { super.onResume(); handler.post(tick); handler.post(checkGoogle); updates.resume(); }
    protected void onPause() { updates.pause(); handler.removeCallbacks(checkGoogle); handler.removeCallbacks(tick); super.onPause(); }
    protected void onDestroy() {
        syncGeneration++;
        streaming.destroy();
        if (player != null) player.notifyUI = null;
        queryGeneration++;
        handler.removeCallbacks(searchNow);
        searchPool.shutdownNow();
        ioPool.shutdownNow();
        try { unbindService(link); } catch (IllegalArgumentException ignored) {}
        super.onDestroy();
    }

    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        if (nowPlayingOpen) {
            setNowPlayingOpen(false);
        } else if (activeTab != TAB_HOME) {
            activeTab = TAB_HOME;
            buildShell();
        } else {
            super.onBackPressed();
        }
    }

    private int dp(int v) {
        return Math.round(v * getResources().getDisplayMetrics().density);
    }

    private Bitmap icon(String name) {
        if (!art.containsKey(name)) {
            try (InputStream s = getAssets().open(name + ".png")) {
                art.put(name, BitmapFactory.decodeStream(s));
            } catch (IOException e) {
                throw new IllegalStateException("Missing icon " + name, e);
            }
        }
        return art.get(name);
    }

    private int surfaceBase() {
        if (theme == 0 && seaGlass) return 0x0b5867;
        return GLASS[theme] & 0xffffff;
    }

    private int accentColor() {
        if (theme == 0 && seaGlass) return 0xff8df7e4;
        return ACCENT[theme];
    }

    private int inkColor() {
        if (theme == 0 && seaGlass) return 0xff062c33;
        return INK[theme];
    }

    private GradientDrawable backdropGradient() {
        if (theme == 0 && seaGlass) {
            return new GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM,
                new int[]{0xff0a3d52, 0xff0f6d7d, 0xff22a39e});
        }
        return new GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM,
            new int[]{SKY[theme], MID[theme], SEA[theme]});
    }

    // Translucent frosted glass panel (matches Echofern Studio 95 Liquid Glass)
    private GradientDrawable glassPanel(int alphaTop, int alphaBot, int radiusDp, int strokeColor) {
        int base = surfaceBase();
        GradientDrawable d = new GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM,
            new int[]{(alphaTop << 24) | base, (alphaBot << 24) | base});
        d.setCornerRadius(dp(radiusDp));
        d.setStroke(dp(1), strokeColor);
        return d;
    }

    private GradientDrawable cardGlass(int radiusDp) {
        return glassPanel(0x98, 0xcc, radiusDp, 0x38ffffff);
    }

    private GradientDrawable chromeGlass(int radiusDp) {
        return glassPanel(0xb8, 0xe8, radiusDp, 0x48ffffff);
    }

    private GradientDrawable activePill(int radiusDp) {
        GradientDrawable d = new GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM,
            new int[]{0xf2ecffff, accentColor()});
        d.setCornerRadius(dp(radiusDp));
        d.setStroke(dp(1), 0xffffffff);
        return d;
    }

    private GradientDrawable tileGradient(int variant, int radiusDp) {
        int[][] sets = {
            {0xff1476b8, 0xff0d3c73},
            {0xff22979d, 0xff0f4b69},
            {0xff33795e, 0xff11423b},
            {0xffc66039, 0xff6e2524},
            {0xff4f6fb0, 0xff1d2b57},
            {0xff1d8a8a, 0xff0b3a4a}
        };
        int[] c = sets[Math.abs(variant) % sets.length];
        GradientDrawable d = new GradientDrawable(GradientDrawable.Orientation.TL_BR, c);
        d.setCornerRadius(dp(radiusDp));
        d.setStroke(dp(1), 0x32ffffff);
        return d;
    }

    private int rippleTint(boolean onLight) {
        if (onLight) return (0x26 << 24) | (inkColor() & 0x00ffffff);
        return (0x48 << 24) | (accentColor() & 0x00ffffff);
    }

    private Drawable ripple(Drawable base) {
        return ripple(base, false);
    }

    private Drawable ripple(Drawable base, boolean onLight) {
        return new RippleDrawable(ColorStateList.valueOf(rippleTint(onLight)), base, null);
    }

    // Subtle tactile press magnification (Apple Music / Liquid Glass feel)
    private void addPressZoom(View v, float scale) {
        v.setOnTouchListener((view, ev) -> {
            int action = ev.getActionMasked();
            if (action == MotionEvent.ACTION_DOWN) {
                view.animate()
                    .scaleX(scale).scaleY(scale)
                    .setDuration(110)
                    .setInterpolator(new android.view.animation.DecelerateInterpolator())
                    .start();
            } else if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) {
                view.animate()
                    .scaleX(1f).scaleY(1f)
                    .setDuration(180)
                    .setInterpolator(new android.view.animation.OvershootInterpolator(1.6f))
                    .start();
            }
            return false;
        });
    }

    private LinearLayout box(boolean vertical) {
        LinearLayout l = new LinearLayout(this);
        l.setOrientation(vertical ? LinearLayout.VERTICAL : LinearLayout.HORIZONTAL);
        l.setGravity(Gravity.CENTER_VERTICAL);
        return l;
    }

    private TextView label(String text, float sp, boolean mono, int color) {
        TextView t = new TextView(this);
        t.setText(text);
        t.setTextSize(sp);
        t.setTextColor(color);
        t.setGravity(Gravity.CENTER_VERTICAL);
        if (mono) {
            t.setTypeface(pixel);
            t.setLetterSpacing(0.01f);
        } else {
            t.setTypeface(bodyFont);
            t.setLetterSpacing(-0.005f);
        }
        return t;
    }

    private void singleLine(TextView t) {
        t.setSingleLine(true);
        t.setEllipsize(TextUtils.TruncateAt.END);
    }

    private ImageView iconView(String name, int sizeDp) {
        ImageView iv = new ImageView(this);
        iv.setImageBitmap(icon(name));
        iv.setScaleType(ImageView.ScaleType.FIT_CENTER);
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(dp(sizeDp), dp(sizeDp));
        iv.setLayoutParams(p);
        return iv;
    }

    private Button pillButton(String text, boolean active, Runnable onClick) {
        Button b = new Button(this);
        b.setText(text);
        b.setAllCaps(false);
        b.setTextSize(13f);
        b.setTypeface(active ? bodySemiBold : bodyMedium);
        b.setLetterSpacing(0.01f);
        b.setTextColor(active ? inkColor() : Color.WHITE);
        b.setPadding(dp(14), 0, dp(14), 0);
        b.setMinWidth(0);
        b.setMinimumWidth(0);
        b.setMinHeight(dp(34));
        b.setMinimumHeight(dp(34));
        b.setBackground(ripple(active ? activePill(17) : glassPanel(0x72, 0xaa, 17, 0x36ffffff), active));
        addPressZoom(b, 1.045f);
        b.setOnClickListener(v -> onClick.run());
        return b;
    }

    private ImageButton roundControl(String iconName, String desc, boolean primary, int sizeDp, Runnable action) {
        ImageButton b = new ImageButton(this);
        b.setImageBitmap(icon(iconName));
        b.setScaleType(ImageView.ScaleType.FIT_CENTER);
        int pad = primary ? dp(sizeDp / 4) : dp(sizeDp / 4 + 1);
        b.setPadding(pad, pad, pad, pad);
        b.setContentDescription(desc);
        b.setBackground(ripple(primary ? activePill(sizeDp / 2) : glassPanel(0x70, 0xaa, sizeDp / 2, 0x32ffffff), primary));
        addPressZoom(b, primary ? 1.07f : 1.06f);
        b.setOnClickListener(v -> action.run());
        return b;
    }

    private void buildShell() {
        rootFrame = new FrameLayout(this) {
            final Paint brush = new Paint();
            protected void onDraw(Canvas c) {
                super.onDraw(c);
                int w = getWidth(), h = getHeight(), u = dp(4);
                // Subtle retro studio grid
                brush.setColor(0x10ffffff);
                for (int x = 0; x < w; x += u * 7) c.drawLine(x, 0, x, h, brush);
                for (int y = 0; y < h; y += u * 7) c.drawLine(0, y, w, y, brush);
                // Pixel clouds matching desktop Studio 95 sky
                brush.setColor(0x46ffffff);
                for (int j = 0; j < 4; j++) {
                    float x = w * (j % 2 == 0 ? 0.62f : 0.03f), y = h * (0.07f + j * 0.22f);
                    for (int k = 0; k < 4; k++) {
                        c.drawRect(x + k * 3 * u, y - k * u, x + (21 - k * 3) * u, y + (1 - k) * u, brush);
                    }
                }
                // Floating pixel ambient glyphs matching Linux Studio 95 sky
                brush.setAlpha(145);
                String[] glyphs = {"Star", "Heart", "Wave", "Music", "Folder", "Desktop", "Photo", "Mic", "Bell", "Queue", "Devices", "Pin"};
                for (int j = 0; j < 12; j++) {
                    int sz = dp(j % 3 == 0 ? 24 : 18);
                    int gx = ((j * dp(113) + dp(18)) % Math.max(1, w - sz - dp(8))) + dp(4);
                    int gy = ((j * dp(131) + dp(26)) % Math.max(1, h - sz - dp(8))) + dp(4);
                    ambientRect.set(gx, gy, gx + sz, gy + sz);
                    c.drawBitmap(icon(glyphs[j % glyphs.length]), null, ambientRect, brush);
                }
            }
        };
        rootFrame.setBackground(backdropGradient());
        rootFrame.setWillNotDraw(false);

        LinearLayout mainColumn = box(true);
        mainColumn.setLayoutParams(new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        // Scrollable tab content area
        ScrollView scroller = new ScrollView(this);
        scroller.setFillViewport(true);
        scroller.setVerticalScrollBarEnabled(false);
        contentContainer = box(true);
        contentContainer.setPadding(dp(14), dp(8), dp(14), dp(14));
        scroller.addView(contentContainer, new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        LinearLayout.LayoutParams sp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f);
        mainColumn.addView(scroller, sp);

        // Floating Apple Music-style Mini Player + Tab Bar dock
        LinearLayout bottomDock = box(true);
        bottomDock.setPadding(dp(12), dp(4), dp(12), dp(10));
        bottomDock.addView(buildMiniPlayer(), new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        View spacer = new View(this);
        bottomDock.addView(spacer, new LinearLayout.LayoutParams(1, dp(8)));
        bottomDock.addView(buildTabBar(), new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, dp(62)));
        mainColumn.addView(bottomDock, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        rootFrame.addView(mainColumn);

        // Full-screen Now Playing sheet overlay (Apple Music style)
        nowPlayingOverlay = buildNowPlayingSheet();
        nowPlayingOverlay.setVisibility(nowPlayingOpen ? View.VISIBLE : View.GONE);
        rootFrame.addView(nowPlayingOverlay, new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        rootFrame.setOnApplyWindowInsetsListener((v, wi) -> {
            if (Build.VERSION.SDK_INT >= 30) {
                Insets i = wi.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
                mainColumn.setPadding(i.left, i.top, i.right, i.bottom);
                nowPlayingOverlay.setPadding(i.left, i.top, i.right, i.bottom);
            } else {
                mainColumn.setPadding(0, dp(6), 0, dp(6));
            }
            return wi;
        });

        renderActiveTab();
        setContentView(rootFrame);
        streaming.attach();
        refresh();
    }

    private View buildMiniPlayer() {
        LinearLayout card = box(true);
        card.setBackground(ripple(chromeGlass(20)));
        card.setElevation(dp(6));
        card.setClickable(true);
        addPressZoom(card, 1.022f);
        card.setOnClickListener(v -> setNowPlayingOpen(true));

        LinearLayout row = box(false);
        row.setPadding(dp(10), dp(8), dp(10), dp(6));

        miniArt = new ImageView(this);
        miniArt.setImageBitmap(icon("Music"));
        miniArt.setScaleType(ImageView.ScaleType.CENTER_CROP);
        miniArt.setBackground(tileGradient(0, 10));
        miniArt.setPadding(dp(6), dp(6), dp(6), dp(6));
        miniArt.setClipToOutline(true);
        row.addView(miniArt, new LinearLayout.LayoutParams(dp(42), dp(42)));

        LinearLayout meta = box(true);
        meta.setPadding(dp(10), 0, dp(8), 0);
        miniTitle = label("Not Playing", 14f, false, Color.WHITE);
        miniTitle.setTypeface(bodySemiBold);
        singleLine(miniTitle);
        miniSub = label("Tap to open player", 11.5f, false, 0xd0e8ffFF);
        singleLine(miniSub);
        meta.addView(miniTitle);
        meta.addView(miniSub);
        row.addView(meta, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

        miniPlay = new ImageButton(this);
        miniPlay.setImageBitmap(icon("Play"));
        miniPlay.setScaleType(ImageView.ScaleType.FIT_CENTER);
        miniPlay.setPadding(dp(9), dp(9), dp(9), dp(9));
        miniPlay.setContentDescription("Play");
        miniPlay.setBackground(ripple(activePill(18), true));
        addPressZoom(miniPlay, 1.08f);
        miniPlay.setOnClickListener(v -> {
            if (streaming.active()) streaming.toggle();
            else if (player == null || player.tracks.isEmpty()) pickFiles();
            else player.toggle();
        });
        row.addView(miniPlay, new LinearLayout.LayoutParams(dp(38), dp(38)));

        View gap = new View(this);
        row.addView(gap, new LinearLayout.LayoutParams(dp(6), 1));

        miniNext = new ImageButton(this);
        miniNext.setImageBitmap(icon("SkipForward"));
        miniNext.setScaleType(ImageView.ScaleType.FIT_CENTER);
        miniNext.setPadding(dp(9), dp(9), dp(9), dp(9));
        miniNext.setContentDescription("Next");
        miniNext.setBackground(ripple(glassPanel(0x60, 0x99, 18, 0x2effffff)));
        addPressZoom(miniNext, 1.08f);
        miniNext.setOnClickListener(v -> { if (streaming.active()) streaming.command("next"); else if (player != null) player.skip(1); });
        row.addView(miniNext, new LinearLayout.LayoutParams(dp(38), dp(38)));

        card.addView(row, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        miniBar = new ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal);
        miniBar.setProgressTintList(ColorStateList.valueOf(accentColor()));
        miniBar.setProgressBackgroundTintList(ColorStateList.valueOf(0x28ffffff));
        miniBar.setPadding(dp(12), 0, dp(12), dp(6));
        card.addView(miniBar, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, dp(10)));

        return card;
    }

    private View buildTabBar() {
        LinearLayout bar = box(false);
        bar.setBackground(chromeGlass(26));
        bar.setPadding(dp(6), dp(5), dp(6), dp(5));
        bar.setElevation(dp(8));

        String[] labels = {"Home", "Search", "Library", "Local"};
        String[] icons  = {"Home", "Search", "Library", "Folder"};
        for (int i = 0; i < labels.length; i++) {
            final int idx = i;
            boolean on = (activeTab == i);
            LinearLayout item = box(true);
            item.setGravity(Gravity.CENTER);
            item.setPadding(dp(4), dp(5), dp(4), dp(5));
            item.setContentDescription(labels[i]);
            item.setBackground(ripple(on ? activePill(20) : new ColorDrawable(Color.TRANSPARENT), on));
            addPressZoom(item, 1.05f);
            item.setOnClickListener(v -> {
                if (activeTab != idx) {
                    activeTab = idx;
                    buildShell();
                }
            });
            ImageView iv = iconView(icons[i], 22);
            TextView tv = label(labels[i], 10.5f, false, on ? inkColor() : 0xddebf7FF);
            tv.setTypeface(on ? bodySemiBold : bodyFont);
            tv.setGravity(Gravity.CENTER);
            LinearLayout.LayoutParams tp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
            tp.topMargin = dp(2);
            item.addView(iv);
            item.addView(tv, tp);
            bar.addView(item, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1f));
        }
        return bar;
    }

    private void setNowPlayingOpen(boolean open) {
        nowPlayingOpen = open;
        if (nowPlayingOverlay != null) {
            nowPlayingOverlay.setVisibility(open ? View.VISIBLE : View.GONE);
            if (open) refresh();
        }
    }

    private FrameLayout buildNowPlayingSheet() {
        FrameLayout sheet = new FrameLayout(this);
        sheet.setBackground(backdropGradient());
        sheet.setClickable(true);

        ScrollView scroll = new ScrollView(this);
        scroll.setFillViewport(true);
        scroll.setVerticalScrollBarEnabled(false);

        LinearLayout col = box(true);
        col.setPadding(dp(22), dp(14), dp(22), dp(24));
        col.setGravity(Gravity.CENTER_HORIZONTAL);

        // Grab handle & dismiss header
        View handle = new View(this);
        handle.setBackground(glassPanel(0xaa, 0xaa, 3, 0x44ffffff));
        LinearLayout.LayoutParams hp = new LinearLayout.LayoutParams(dp(44), dp(5));
        hp.bottomMargin = dp(10);
        col.addView(handle, hp);

        LinearLayout topBar = box(false);
        Button closeBtn = pillButton("Close \u25be", false, () -> setNowPlayingOpen(false));
        topBar.addView(label("NOW PLAYING", 12f, true, 0xccebf7FF),
            new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        topBar.addView(closeBtn);
        col.addView(topBar, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        // Large Apple Music-style hero artwork frame
        FrameLayout artFrame = new FrameLayout(this);
        artFrame.setBackground(glassPanel(0x55, 0x88, 28, 0x55ffffff));
        artFrame.setElevation(dp(12));
        artFrame.setPadding(dp(10), dp(10), dp(10), dp(10));
        fullArt = new ImageView(this);
        fullArt.setImageBitmap(icon("Music"));
        fullArt.setScaleType(ImageView.ScaleType.FIT_CENTER);
        fullArt.setBackground(tileGradient(0, 22));
        fullArt.setPadding(dp(28), dp(28), dp(28), dp(28));
        artFrame.addView(fullArt, new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        LinearLayout.LayoutParams afp = new LinearLayout.LayoutParams(dp(296), dp(296));
        afp.topMargin = dp(24);
        afp.bottomMargin = dp(24);
        col.addView(artFrame, afp);

        // Title / Artist + Heart button
        LinearLayout infoRow = box(false);
        LinearLayout textCol = box(true);
        fullTitle = label("Not Playing", 21f, true, Color.WHITE);
        singleLine(fullTitle);
        fullArtist = label("Echofern", 15f, false, 0xd8f0ffFF);
        singleLine(fullArtist);
        fullAlbum = label("Studio 95", 12f, false, 0xa8d4eaFF);
        singleLine(fullAlbum);
        textCol.addView(fullTitle);
        textCol.addView(fullArtist);
        textCol.addView(fullAlbum);
        infoRow.addView(textCol, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

        fullHeart = roundControl("Heart", "Favorite", false, 46, () -> {
            if (player != null && player.current() != null) {
                player.toggleHeart(player.current());
                refresh();
            }
        });
        infoRow.addView(fullHeart, new LinearLayout.LayoutParams(dp(46), dp(46)));
        col.addView(infoRow, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        // Progress SeekBar
        fullSeek = new SeekBar(this);
        fullSeek.setProgressTintList(ColorStateList.valueOf(accentColor()));
        fullSeek.setThumbTintList(ColorStateList.valueOf(Color.WHITE));
        fullSeek.setProgressBackgroundTintList(ColorStateList.valueOf(0x3affffff));
        fullSeek.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            public void onProgressChanged(SeekBar s, int v, boolean from) {
                if (from && !streaming.active() && player != null && player.ready && player.audio != null) player.audio.seekTo(v);
            }
            public void onStartTrackingTouch(SeekBar s) {}
            public void onStopTrackingTouch(SeekBar s) {
                if (streaming.active()) streaming.command("seek?position_ms=" + s.getProgress());
            }
        });
        LinearLayout.LayoutParams skp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, dp(36));
        skp.topMargin = dp(16);
        col.addView(fullSeek, skp);

        LinearLayout times = box(false);
        fullElapsed = label("0:00", 11.5f, false, 0xccebf7FF);
        fullElapsed.setTypeface(bodyFont);
        fullRemaining = label("-0:00", 11.5f, false, 0xccebf7FF);
        fullRemaining.setTypeface(bodyFont);
        times.addView(fullElapsed, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        times.addView(fullRemaining);
        col.addView(times, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        // Main transport row
        LinearLayout transport = box(false);
        transport.setGravity(Gravity.CENTER);
        fullShuffle = roundControl("Shuffle", "Shuffle", false, 46, () -> {
            if (player != null) { player.shuffle = !player.shuffle; refresh(); }
        });
        ImageButton prevBtn = roundControl("SkipBack", "Previous", false, 56, () -> {
            if (streaming.active()) streaming.command("previous"); else if (player != null) player.skip(-1);
        });
        fullPlay = roundControl("Play", "Play", true, 76, () -> {
            if (streaming.active()) streaming.toggle();
            else if (player == null || player.tracks.isEmpty()) pickFiles();
            else player.toggle();
        });
        ImageButton nextBtn = roundControl("SkipForward", "Next", false, 56, () -> {
            if (streaming.active()) streaming.command("next"); else if (player != null) player.skip(1);
        });
        fullRepeat = roundControl("Repeat", "Repeat one", false, 46, () -> {
            if (player != null) { player.repeat = !player.repeat; refresh(); }
        });

        LinearLayout.LayoutParams lpS = new LinearLayout.LayoutParams(dp(46), dp(46));
        LinearLayout.LayoutParams lpN = new LinearLayout.LayoutParams(dp(56), dp(56));
        lpN.leftMargin = dp(12);
        LinearLayout.LayoutParams lpP = new LinearLayout.LayoutParams(dp(76), dp(76));
        lpP.leftMargin = dp(14);
        LinearLayout.LayoutParams lpNx = new LinearLayout.LayoutParams(dp(56), dp(56));
        lpNx.leftMargin = dp(14);
        LinearLayout.LayoutParams lpR = new LinearLayout.LayoutParams(dp(46), dp(46));
        lpR.leftMargin = dp(12);

        transport.addView(fullShuffle, lpS);
        transport.addView(prevBtn, lpN);
        transport.addView(fullPlay, lpP);
        transport.addView(nextBtn, lpNx);
        transport.addView(fullRepeat, lpR);

        LinearLayout.LayoutParams trp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        trp.topMargin = dp(20);
        col.addView(transport, trp);

        // Quick actions row (Apple Music bottom controls + Echofern online jump)
        LinearLayout extras = box(false);
        extras.setGravity(Gravity.CENTER);
        Button addBtn = pillButton("Add files", false, this::pickFiles);
        Button spBtn = pillButton("Spotify \u2197", false, () -> openOnline(true, streaming.active() ? streaming.track.title : player != null && player.current() != null ? player.title() : ""));
        Button ytBtn = pillButton("YouTube \u2197", false, () -> openOnline(false, streaming.active() ? streaming.track.title : player != null && player.current() != null ? player.title() : ""));
        LinearLayout.LayoutParams ep1 = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(36));
        LinearLayout.LayoutParams ep2 = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(36));
        ep2.leftMargin = dp(8);
        LinearLayout.LayoutParams ep3 = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(36));
        ep3.leftMargin = dp(8);
        extras.addView(addBtn, ep1);
        extras.addView(spBtn, ep2);
        extras.addView(ytBtn, ep3);
        LinearLayout.LayoutParams exp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        exp.topMargin = dp(24);
        col.addView(extras, exp);

        scroll.addView(col, new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        sheet.addView(scroll);
        return sheet;
    }

    private void renderActiveTab() {
        contentContainer.removeAllViews();
        contentContainer.addView(buildHeader());
        switch (activeTab) {
            case TAB_HOME:    renderHome();    break;
            case TAB_SEARCH:  renderSearch();  break;
            case TAB_LIBRARY: renderLibrary(); break;
            case TAB_LOCAL:   renderLocal();   break;
        }
    }

    private View buildHeader() {
        LinearLayout head = box(false);
        head.setPadding(dp(2), dp(2), dp(2), dp(10));

        ImageView logo = new ImageView(this);
        logo.setImageResource(getApplicationInfo().icon);
        head.addView(logo, new LinearLayout.LayoutParams(dp(38), dp(38)));

        String[] titles = {"Echofern", "Search", "Library", "Local"};
        TextView h = label(titles[activeTab], 23f, true, Color.WHITE);
        h.setPadding(dp(10), 0, dp(6), 0);
        head.addView(h, new LinearLayout.LayoutParams(0, dp(42), 1f));

        // Keep exact contentDescription contract expected by android/smoke.sh
        themeChip = pillButton(THEMES[theme], false, () -> {
            theme = (theme + 1) % THEMES.length;
            getPreferences(0).edit().putInt("theme", theme).apply();
            buildShell();
        });
        themeChip.setContentDescription("Change theme, " + THEMES[theme]);
        head.addView(themeChip, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(38)));

        // Pixelated Account button (User.png) matching Linux Studio 95 top-right avatar
        ImageButton acctBtn = roundControl("User", "Account & Spotify Sync", false, 38, this::showSpotifyDialog);
        LinearLayout.LayoutParams ap = new LinearLayout.LayoutParams(dp(38), dp(38));
        ap.leftMargin = dp(8);
        head.addView(acctBtn, ap);
        return head;
    }

    private void renderHome() {
        // Horizontal filter pills (All / Music / Favorites / Recent) — matching desktop studio-home.png
        HorizontalScrollView hsv = new HorizontalScrollView(this);
        hsv.setHorizontalScrollBarEnabled(false);
        LinearLayout pills = box(false);
        for (int i = 0; i < HOME_FILTERS.length; i++) {
            final int idx = i;
            Button p = pillButton(HOME_FILTERS[i], homeFilter == i, () -> {
                homeFilter = idx;
                renderActiveTab();
            });
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, dp(34));
            if (i > 0) lp.leftMargin = dp(8);
            pills.addView(p, lp);
        }
        hsv.addView(pills);
        LinearLayout.LayoutParams hsvp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        hsvp.bottomMargin = dp(12);
        contentContainer.addView(hsv, hsvp);

        // 2-column Quick Access Grid (inspired by studio-home.png + Apple Music Top Picks)
        String[] qaTitles = {"Favorites", "Local Files", "Recently Played", "YT Sync", "Spotify Search", "YouTube Search"};
        String[] qaSubs   = {
            (player == null ? 0 : player.hearts.size()) + " saved",
            (player == null ? 0 : player.tracks.size()) + " tracks",
            (player == null ? 0 : player.recentUris.size()) + " played",
            ytSync.totalMatched() + " matched",
            spotify.isConnected() ? spotify.likedTracks.size() + " liked" : "Connect \u2197",
            "Open web \u2197"
        };
        String[] qaIcons  = {"Heart", "Folder", "Clock", "Wave", "Star", "Music"};
        Runnable[] qaActs = {
            () -> { localHeartsOnly = true; activeTab = TAB_LOCAL; buildShell(); },
            () -> { localHeartsOnly = false; activeTab = TAB_LOCAL; buildShell(); },
            () -> { homeFilter = 3; renderActiveTab(); },
            this::showYtSyncDialog,
            () -> { if (spotify.isConnected()) { activeTab = TAB_SEARCH; buildShell(); } else showSpotifyDialog(); },
            () -> openOnline(false, "")
        };

        for (int r = 0; r < 3; r++) {
            LinearLayout row = box(false);
            for (int c = 0; c < 2; c++) {
                int i = r * 2 + c;
                LinearLayout tile = box(false);
                tile.setBackground(ripple(cardGlass(14)));
                tile.setPadding(dp(8), dp(8), dp(10), dp(8));
                addPressZoom(tile, 1.032f);
                tile.setOnClickListener(v -> qaActs[i].run());

                ImageView iv = new ImageView(this);
                iv.setImageBitmap(icon(qaIcons[i]));
                iv.setBackground(tileGradient(i, 10));
                iv.setPadding(dp(8), dp(8), dp(8), dp(8));
                tile.addView(iv, new LinearLayout.LayoutParams(dp(40), dp(40)));

                LinearLayout tx = box(true);
                tx.setPadding(dp(9), 0, 0, 0);
                TextView t1 = label(qaTitles[i], 13f, false, Color.WHITE);
                t1.setTypeface(bodySemiBold);
                singleLine(t1);
                TextView t2 = label(qaSubs[i], 11f, false, 0xbcdbf2FF);
                singleLine(t2);
                tx.addView(t1);
                tx.addView(t2);
                tile.addView(tx, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

                LinearLayout.LayoutParams tp = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
                if (c == 1) tp.leftMargin = dp(8);
                row.addView(tile, tp);
            }
            LinearLayout.LayoutParams rp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
            rp.bottomMargin = dp(8);
            contentContainer.addView(row, rp);
        }

        // Section: Featured / Recently Added Carousel (Apple Music square cards)
        LinearLayout secHead = box(false);
        secHead.setPadding(dp(2), dp(8), dp(2), dp(8));
        secHead.addView(label("Featured & recent", 18f, true, Color.WHITE),
            new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        TextView showAll = label("Local \u203a", 13f, false, accentColor());
        showAll.setOnClickListener(v -> { activeTab = TAB_LOCAL; buildShell(); });
        secHead.addView(showAll);
        contentContainer.addView(secHead);

        HorizontalScrollView cardScroll = new HorizontalScrollView(this);
        cardScroll.setHorizontalScrollBarEnabled(false);
        LinearLayout strip = box(false);

        List<Uri> localItems = filteredTracks(homeFilter == 2, homeFilter == 3, "");
        if (!localItems.isEmpty()) {
            int count = Math.min(8, localItems.size());
            for (int i = 0; i < count; i++) {
                Uri uri = localItems.get(i);
                Bitmap cov = player.cover() != null && uri.equals(player.current()) ? player.cover() : player.covers.get(uri);
                String t = player.titles.getOrDefault(uri, "Audio");
                String a = player.artists.getOrDefault(uri, "Local file");
                strip.addView(squareAlbumCard(t, a, cov, i, () -> {
                    streaming.stop();
                    player.select(player.tracks.indexOf(uri));
                    setNowPlayingOpen(true);
                }), cardParams(i > 0));
            }
        } else {
            // Showcase Echofern-themed discovery cards matching desktop studio-home.png
            String[][] samples = {
                {"Add Your Music", "Import MP3, FLAC, WAV", "Music"},
                {"Studio 95", "Classic blue glass", "Wave"},
                {"Pine Bay", "Deep forest tint", "Star"},
                {"Sunset FM", "Warm evening glow", "Heart"}
            };
            for (int i = 0; i < samples.length; i++) {
                final int idx = i;
                strip.addView(squareAlbumCard(samples[i][0], samples[i][1], icon(samples[i][2]), i, () -> {
                    if (idx == 0) pickFiles();
                    else {
                        theme = idx - 1;
                        seaGlass = false;
                        getPreferences(0).edit().putInt("theme", theme).putBoolean("sea_glass", false).apply();
                        buildShell();
                    }
                }), cardParams(i > 0));
            }
        }
        cardScroll.addView(strip);
        contentContainer.addView(cardScroll);

        // Quick Import banner when library is empty
        if (player == null || player.tracks.isEmpty()) {
            LinearLayout cta = box(false);
            cta.setBackground(cardGlass(18));
            cta.setPadding(dp(14), dp(14), dp(14), dp(14));
            LinearLayout tx = box(true);
            TextView t1 = label("Your music, here", 16f, true, Color.WHITE);
            TextView t2 = label("Add audio files from your phone with real cover art & background playback.", 12f, false, 0xc8e4f6FF);
            tx.addView(t1);
            tx.addView(t2);
            cta.addView(tx, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
            Button add = pillButton("Add files", true, this::pickFiles);
            LinearLayout.LayoutParams ap = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(40));
            ap.leftMargin = dp(10);
            cta.addView(add, ap);
            LinearLayout.LayoutParams cp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
            cp.topMargin = dp(14);
            contentContainer.addView(cta, cp);
        }
    }

    private LinearLayout.LayoutParams cardParams(boolean gap) {
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(dp(136), ViewGroup.LayoutParams.WRAP_CONTENT);
        if (gap) lp.leftMargin = dp(10);
        return lp;
    }

    private View squareAlbumCard(String title, String sub, Bitmap artBmp, int variant, Runnable onClick) {
        LinearLayout card = box(true);
        card.setBackground(ripple(cardGlass(16)));
        card.setPadding(dp(8), dp(8), dp(8), dp(10));
        addPressZoom(card, 1.036f);
        card.setOnClickListener(v -> onClick.run());

        ImageView img = new ImageView(this);
        img.setBackground(tileGradient(variant, 12));
        if (artBmp != null) {
            img.setImageBitmap(artBmp);
            img.setScaleType(artBmp.getWidth() > 128 ? ImageView.ScaleType.CENTER_CROP : ImageView.ScaleType.FIT_CENTER);
            if (artBmp.getWidth() <= 128) img.setPadding(dp(20), dp(20), dp(20), dp(20));
        }
        card.addView(img, new LinearLayout.LayoutParams(dp(120), dp(120)));

        TextView t1 = label(title, 13f, false, Color.WHITE);
        t1.setTypeface(bodySemiBold);
        singleLine(t1);
        t1.setPadding(dp(2), dp(8), dp(2), 0);
        TextView t2 = label(sub, 11f, false, 0xbcdbf2FF);
        singleLine(t2);
        t2.setPadding(dp(2), dp(1), dp(2), 0);
        card.addView(t1);
        card.addView(t2);
        return card;
    }

    private void renderSearch() {
        searchInput = new EditText(this);
        searchInput.setSingleLine();
        searchInput.setHint("Artists, songs, albums, or local files");
        searchInput.setHintTextColor(0xb8d8efFF);
        searchInput.setTextColor(Color.WHITE);
        searchInput.setTextSize(15f);
        searchInput.setTypeface(bodyFont);
        searchInput.setBackground(glassPanel(0x98, 0xc8, 18, 0x44ffffff));
        searchInput.setPadding(dp(16), dp(12), dp(16), dp(12));
        searchInput.setText(searchQuery);
        searchInput.setImeOptions(EditorInfo.IME_ACTION_SEARCH);
        searchInput.setOnEditorActionListener((v, a, e) -> {
            if (a == EditorInfo.IME_ACTION_SEARCH) {
                searchQuery = searchInput.getText().toString();
                if (player != null) player.recordSearch(searchQuery);
                runSpotifyCatalogSearch(searchQuery);
                return true;
            }
            return false;
        });
        searchInput.addTextChangedListener(new TextWatcher() {
            public void beforeTextChanged(CharSequence s, int start, int count, int after) {}
            public void onTextChanged(CharSequence s, int start, int before, int count) {}
            public void afterTextChanged(Editable s) {
                searchQuery = s.toString();
                queryGeneration++;
                handler.removeCallbacks(searchNow);
                handler.postDelayed(searchNow, 160);
            }
        });
        LinearLayout.LayoutParams ip = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, dp(48));
        ip.bottomMargin = dp(10);
        contentContainer.addView(searchInput, ip);

        LinearLayout providers = box(false);
        Button sp = pillButton("Search Spotify \u2197", false, () -> {
            String q = searchInput.getText().toString().trim();
            if (player != null && !q.isEmpty()) player.recordSearch(q);
            openOnline(true, q);
        });
        Button yt = pillButton("Search YouTube \u2197", false, () -> {
            String q = searchInput.getText().toString().trim();
            if (player != null && !q.isEmpty()) player.recordSearch(q);
            openOnline(false, q);
        });
        LinearLayout.LayoutParams p1 = new LinearLayout.LayoutParams(0, dp(42), 1f);
        LinearLayout.LayoutParams p2 = new LinearLayout.LayoutParams(0, dp(42), 1f);
        p2.leftMargin = dp(8);
        providers.addView(sp, p1);
        providers.addView(yt, p2);
        LinearLayout.LayoutParams pvp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        pvp.bottomMargin = dp(14);
        contentContainer.addView(providers, pvp);

        if (player != null && !player.recentSearches.isEmpty()) {
            contentContainer.addView(label("Recent searches", 15f, true, Color.WHITE));
            HorizontalScrollView hsv = new HorizontalScrollView(this);
            hsv.setHorizontalScrollBarEnabled(false);
            LinearLayout chips = box(false);
            for (int i = 0; i < player.recentSearches.size(); i++) {
                String term = player.recentSearches.get(i);
                Button chip = pillButton(term, false, () -> {
                    searchInput.setText(term);
                    searchInput.setSelection(term.length());
                    runSpotifyCatalogSearch(term);
                });
                LinearLayout.LayoutParams cp = new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.WRAP_CONTENT, dp(34));
                if (i > 0) cp.leftMargin = dp(6);
                chips.addView(chip, cp);
            }
            hsv.addView(chips);
            LinearLayout.LayoutParams hp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
            hp.topMargin = dp(6);
            hp.bottomMargin = dp(14);
            contentContainer.addView(hsv, hp);
        }

        results = box(true);
        contentContainer.addView(results);
        renderResults();
    }

    private void renderResults() {
        if (results == null || activeTab != TAB_SEARCH) return;
        results.removeAllViews();
        if (searchQuery.trim().isEmpty()) return;
        results.addView(label("Spotify catalog", 15f, true, Color.WHITE));
        if (!spotify.isConnected()) {
            results.addView(pillButton("Connect Spotify", true, this::showSpotifyDialog));
        } else {
            results.addView(label(catalogSearching ? "Searching…" : catalogMessage, 12f, false, 0xbcdbf2FF));
            for (SpotifySync.TrackItem item : catalogResults) results.addView(spotifyTrackRow(item, Collections.emptyList(), 0));
        }
        libraryHits(results, searchQuery);
    }

    private void runSpotifyCatalogSearch(String q) {
        handler.removeCallbacks(searchNow);
        int generation = ++queryGeneration;
        if (pendingCatalog != null) pendingCatalog.cancel(true);
        String key = q.trim().toLowerCase(Locale.ROOT);
        catalogResults = recentCatalog.getOrDefault(key, Collections.emptyList());
        catalogSearching = spotify.isConnected() && !key.isEmpty() && !recentCatalog.containsKey(key);
        catalogMessage = catalogResults.size() + " catalog results";
        renderResults();
        if (!catalogSearching) return;
        pendingCatalog = searchPool.submit(() -> {
            try {
                List<SpotifySync.TrackItem> found = spotify.searchCatalog(q.trim());
                handler.post(() -> {
                    if (generation != queryGeneration) return;
                    catalogSearching = false;
                    catalogResults = found;
                    if (recentCatalog.size() >= 24) recentCatalog.remove(recentCatalog.keySet().iterator().next());
                    recentCatalog.put(key, found);
                    catalogMessage = found.isEmpty() ? "No catalog matches." : found.size() + " catalog results";
                    renderResults();
                });
            } catch (Exception e) {
                handler.post(() -> {
                    if (generation != queryGeneration) return;
                    catalogSearching = false;
                    catalogMessage = "Spotify search unavailable. Press Search to retry.";
                    renderResults();
                });
            }
        });
    }

    private void libraryHits(LinearLayout area, String text) {
        String q = text.trim().toLowerCase(Locale.ROOT);
        if (q.isEmpty()) return;
        String[] terms = q.split("\\s+");
        List<YtSync.Candidate> pool = localCandidates();
        pool.addAll(spotify.asCandidates());
        for (YtSync.Snapshot list : ytSync.snapshots)
            for (YtSync.MatchedRow row : list.rows) if (row.match != null) pool.add(row.match);
        List<YtSync.Candidate> found = new ArrayList<>();
        Set<String> seen = new HashSet<>();
        outer: for (YtSync.Candidate t : pool) {
            if (!seen.add(t.id)) continue;
            String meta = (t.title + " " + t.artist).toLowerCase(Locale.ROOT);
            for (String word : terms) if (!meta.contains(word)) continue outer;
            found.add(t);
        }
        area.addView(label("Library songs · " + found.size(), 15f, true, Color.WHITE));
        showSongs(area, found, 0);
    }

    private void showSongs(LinearLayout area, List<YtSync.Candidate> tracks, int start) {
        int end = Math.min(start + 20, tracks.size());
        for (int i = start; i < end; i++) {
            YtSync.Candidate t = tracks.get(i);
            if (t.isLocal) {
                if (player != null && player.tracks.contains(Uri.parse(t.id))) area.addView(trackRow(Uri.parse(t.id)));
            } else {
                area.addView(spotifyTrackRow(new SpotifySync.TrackItem(t.id,t.title,t.artist,"",t.coverUrl,0), tracks, i));
            }
        }
        if (end < tracks.size()) {
            Button more = pillButton("Show more", false, () -> {});
            more.setOnClickListener(v -> { area.removeView(more); showSongs(area, tracks, end); });
            area.addView(more);
        }
    }

    private View spotifyTrackRow(SpotifySync.TrackItem item, List<YtSync.Candidate> tracks, int offset) {
        LinearLayout row = box(false);
        row.setBackground(ripple(cardGlass(16)));
        row.setPadding(dp(8), dp(8), dp(10), dp(8));
        addPressZoom(row, 1.018f);
        row.setOnClickListener(v -> {
            if (playlistDialog != null) playlistDialog.dismiss();
            // Instant local playback if the user already has this song locally!
            List<YtSync.Candidate> locals = localCandidates();
            YtSync.MatchedRow m = YtSync.chooseBest(new YtSync.Entry("sp", item.title + " - " + item.artist, item.artist), locals);
            if (m.match != null && m.match.isLocal && player != null) {
                int idx = player.tracks.indexOf(Uri.parse(m.match.id));
                if (idx >= 0) {
                    streaming.stop();
                    player.select(idx);
                    setNowPlayingOpen(true);
                    return;
                }
            }
            if (!spotify.canControl()) {
                showSpotifyDialog();
                return;
            }
            List<String> queue = new ArrayList<>();
            queue.add(item.uri);
            for (int n=offset+1; n<tracks.size() && queue.size()<100; n++) {
                YtSync.Candidate next = tracks.get(n);
                if (!next.isLocal && next.id.matches("spotify:track:[A-Za-z0-9]+")) queue.add(next.id);
            }
            if (player != null) player.pause();
            streaming.start(item, queue);
            setNowPlayingOpen(true);
        });

        ImageView thumb = new ImageView(this);
        thumb.setBackground(tileGradient(Math.abs(item.title.hashCode()), 10));
        Bitmap cached = spotify.getCachedArt(item.coverUrl);
        if (cached != null) {
            thumb.setImageBitmap(cached);
            thumb.setScaleType(ImageView.ScaleType.CENTER_CROP);
        } else {
            thumb.setImageBitmap(icon("Music"));
            thumb.setPadding(dp(8), dp(8), dp(8), dp(8));
            if (!item.coverUrl.isEmpty()) {
                ioPool.execute(() -> {
                    Bitmap b = spotify.fetchArt(item.coverUrl);
                    if (b != null) handler.post(() -> {
                        thumb.setPadding(0, 0, 0, 0);
                        thumb.setScaleType(ImageView.ScaleType.CENTER_CROP);
                        thumb.setImageBitmap(b);
                    });
                });
            }
        }
        row.addView(thumb, new LinearLayout.LayoutParams(dp(44), dp(44)));

        LinearLayout meta = box(true);
        meta.setPadding(dp(10), 0, dp(6), 0);
        TextView t1 = label(item.title, 14f, false, Color.WHITE);
        t1.setTypeface(bodySemiBold);
        singleLine(t1);
        TextView t2 = label(item.artist + (item.album.isEmpty() ? "" : " \u00b7 " + item.album), 11.5f, false, 0xbcdbf2FF);
        singleLine(t2);
        meta.addView(t1);
        meta.addView(t2);
        row.addView(meta, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        row.addView(label("▶", 14f, false, accentColor()));

        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.topMargin = dp(6);
        row.setLayoutParams(lp);
        return row;
    }

    private void pickMix(List<YtSync.Snapshot> lists, YtSync.Snapshot first) {
        String[] names = new String[lists.size()];
        for (int i=0; i<names.length; i++) names[i] = lists.get(i).name;
        present(panel(first == null ? "First playlist" : "Second playlist")
            .setItems(names,(dialog,n) -> {
                YtSync.Snapshot choice = lists.get(n);
                if (first == null) {
                    List<YtSync.Snapshot> others = new ArrayList<>(lists);
                    others.remove(choice);
                    pickMix(others, choice);
                } else {
                    YtSync.Snapshot mix = YtSync.blend(first, choice);
                    ytSync.snapshots.add(0,mix);
                    ytSync.save();
                    renderActiveTab();
                }
            }).create());
    }

    private void renderLibrary() {
        EditText filter = new EditText(this);
        filter.setHint("Library Search");
        filter.setHintTextColor(0xb8d8efff);
        filter.setSingleLine();
        filter.setTextColor(Color.WHITE);
        filter.setBackground(glassPanel(0x98,0xc8,18,0x44ffffff));
        filter.setPadding(dp(16),dp(12),dp(16),dp(12));
        contentContainer.addView(filter);
        LinearLayout matches = box(true);
        contentContainer.addView(matches);
        filter.addTextChangedListener(new TextWatcher() {
            final Runnable update = () -> {
                matches.removeAllViews();
                libraryHits(matches, filter.getText().toString());
            };
            public void beforeTextChanged(CharSequence s,int start,int count,int after) {}
            public void onTextChanged(CharSequence s,int start,int before,int count) {}
            public void afterTextChanged(Editable s) {
                handler.removeCallbacks(update);
                handler.postDelayed(update,100);
            }
        });
        List<YtSync.Snapshot> lists = new ArrayList<>(ytSync.snapshots);
        List<YtSync.Snapshot> mixable = new ArrayList<>(lists);
        mixable.removeIf(l -> l.matchedCount() == 0);
        if (mixable.size() >= 2) {
            contentContainer.addView(pillButton("Mix two playlists",true,() -> pickMix(mixable,null)));
        }
        for (YtSync.Snapshot list : lists) {
            contentContainer.addView(pillButton(list.name + " · " + list.matchedCount(),false,() -> {
                ScrollView scroll = new ScrollView(this);
                LinearLayout area = box(true);
                scroll.addView(area);
                List<YtSync.Candidate> songs = new ArrayList<>();
                for (YtSync.MatchedRow r : list.rows) if (r.match != null) songs.add(r.match);
                showSongs(area,songs,0);
                AlertDialog.Builder actions = panel(list.name)
                    .setView(scroll).setNegativeButton("Done", null);
                if (!list.id.startsWith("mix-")) actions.setPositiveButton("Refresh", (dialog, which) ->
                    refreshYoutube(list.id.startsWith("manual-") ? null : list.id, "", list));
                playlistDialog = present(actions.create());
                playlistDialog.setOnDismissListener(d -> playlistDialog = null);
            }));
        }
        String[] rows = {"Favorites", "Local Tracks", "Recently Played", "Spotify Sync", "YT Sync", "Import Audio Files", "App updates"};
        String[] icons = {"Heart", "Music", "Clock", "Star", "Wave", "Plus", "Download"};
        String[] counts = {
            (player == null ? 0 : player.hearts.size()) + " tracks",
            (player == null ? 0 : player.tracks.size()) + " tracks",
            (player == null ? 0 : player.recentUris.size()) + " tracks",
            spotify.isConnected() ? spotify.likedTracks.size() + " liked" : "Connect",
            ytSync.snapshots.size() + " snapshots",
            "MP3, FLAC, M4A, WAV", "Check GitHub"
        };
        Runnable[] actions = {
            () -> { localHeartsOnly = true; activeTab = TAB_LOCAL; buildShell(); },
            () -> { localHeartsOnly = false; activeTab = TAB_LOCAL; buildShell(); },
            () -> { homeFilter = 3; activeTab = TAB_HOME; buildShell(); },
            this::showSpotifyDialog,
            this::showYtSyncDialog,
            this::pickFiles, updates::settings
        };

        LinearLayout group = box(true);
        group.setBackground(cardGlass(20));
        group.setPadding(dp(6), dp(6), dp(6), dp(6));
        for (int i = 0; i < rows.length; i++) {
            final int idx = i;
            LinearLayout r = box(false);
            r.setPadding(dp(12), dp(12), dp(12), dp(12));
            r.setBackground(ripple(new ColorDrawable(Color.TRANSPARENT)));
            r.setOnClickListener(v -> actions[idx].run());
            ImageView iv = iconView(icons[i], 26);
            iv.setBackground(tileGradient(i, 8));
            iv.setPadding(dp(4), dp(4), dp(4), dp(4));
            r.addView(iv, new LinearLayout.LayoutParams(dp(36), dp(36)));
            TextView tv = label(rows[i], 15.5f, false, Color.WHITE);
            tv.setTypeface(bodySemiBold);
            tv.setPadding(dp(12), 0, 0, 0);
            r.addView(tv, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
            r.addView(label(counts[i] + "  \u203a", 12.5f, false, 0xbcdbf2FF));
            group.addView(r);
        }
        contentContainer.addView(group);

        // Theme & Glass Settings (matching desktop Studio 95 blue default + Sea Glass option)
        LinearLayout.LayoutParams secP = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        secP.topMargin = dp(18);
        secP.bottomMargin = dp(8);
        contentContainer.addView(label("Appearance", 17f, true, Color.WHITE), secP);

        LinearLayout themeRow = box(false);
        for (int i = 0; i < THEMES.length; i++) {
            final int idx = i;
            Button tb = pillButton(THEMES[i], theme == idx && !(idx == 0 && seaGlass), () -> {
                theme = idx;
                if (idx != 0) seaGlass = false;
                getPreferences(0).edit().putInt("theme", theme).putBoolean("sea_glass", seaGlass).apply();
                buildShell();
            });
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(0, dp(42), 1f);
            if (i > 0) lp.leftMargin = dp(8);
            themeRow.addView(tb, lp);
        }
        contentContainer.addView(themeRow);

        LinearLayout tintRow = box(false);
        tintRow.setBackground(cardGlass(16));
        tintRow.setPadding(dp(14), dp(12), dp(14), dp(12));
        LinearLayout tx = box(true);
        tx.addView(label("Sea Glass tint", 14.5f, false, Color.WHITE));
        tx.addView(label("Optional aqua glass for Studio 95", 11.5f, false, 0xbcdbf2FF));
        tintRow.addView(tx, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        Button toggle = pillButton(seaGlass ? "On" : "Off", seaGlass, () -> {
            theme = 0;
            seaGlass = !seaGlass;
            getPreferences(0).edit().putInt("theme", theme).putBoolean("sea_glass", seaGlass).apply();
            buildShell();
        });
        tintRow.addView(toggle);
        LinearLayout.LayoutParams trp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        trp.topMargin = dp(10);
        contentContainer.addView(tintRow, trp);
    }

    private void renderLocal() {
        LinearLayout top = box(false);
        Button allBtn = pillButton("All tracks", !localHeartsOnly, () -> {
            localHeartsOnly = false;
            renderActiveTab();
        });
        Button favBtn = pillButton("Favorites", localHeartsOnly, () -> {
            localHeartsOnly = true;
            renderActiveTab();
        });
        Button addBtn = pillButton("+ Add", true, this::pickFiles);
        LinearLayout.LayoutParams b1 = new LinearLayout.LayoutParams(0, dp(38), 1f);
        LinearLayout.LayoutParams b2 = new LinearLayout.LayoutParams(0, dp(38), 1f);
        b2.leftMargin = dp(6);
        LinearLayout.LayoutParams b3 = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(38));
        b3.leftMargin = dp(6);
        top.addView(allBtn, b1);
        top.addView(favBtn, b2);
        top.addView(addBtn, b3);
        contentContainer.addView(top);

        List<Uri> items = filteredTracks(localHeartsOnly, false, "");
        localStatus = label(items.size() == 1 ? "1 local track" : items.size() + " local tracks", 12.5f, false, 0xccebf7FF);
        localStatus.setPadding(dp(2), dp(8), dp(2), dp(6));
        contentContainer.addView(localStatus);

        if (items.isEmpty()) {
            contentContainer.addView(emptyCard(
                localHeartsOnly ? "No favorites yet" : "Your music, here",
                "Tap + Add to pick audio files from your device.", "Music"));
        } else {
            for (Uri uri : items) contentContainer.addView(trackRow(uri));
        }
    }

    private View emptyCard(String title, String sub, String iconName) {
        LinearLayout box = box(true);
        box.setGravity(Gravity.CENTER);
        box.setBackground(cardGlass(22));
        box.setPadding(dp(20), dp(34), dp(20), dp(34));
        ImageView iv = iconView(iconName, 56);
        box.addView(iv);
        TextView t1 = label(title, 18f, true, Color.WHITE);
        t1.setPadding(0, dp(12), 0, dp(4));
        TextView t2 = label(sub, 13f, false, 0xbcdbf2FF);
        t2.setGravity(Gravity.CENTER);
        box.addView(t1);
        box.addView(t2);
        Button add = pillButton("Add audio files", true, this::pickFiles);
        LinearLayout.LayoutParams bp = new LinearLayout.LayoutParams(dp(168), dp(44));
        bp.topMargin = dp(16);
        box.addView(add, bp);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.topMargin = dp(8);
        box.setLayoutParams(lp);
        return box;
    }

    private View trackRow(Uri uri) {
        boolean selected = player != null && uri.equals(player.current());
        boolean heart = player != null && player.isHearted(uri);
        String title = player != null ? player.titles.getOrDefault(uri, "Audio") : "Audio";
        String artist = player != null ? player.artists.getOrDefault(uri, "Local file") : "Local file";
        Long dur = player != null ? player.durations.get(uri) : null;
        Bitmap cov = player != null ? player.covers.get(uri) : null;

        LinearLayout row = box(false);
        row.setBackground(ripple(selected ? glassPanel(0x9a, 0xd8, 16, accentColor()) : cardGlass(16)));
        row.setPadding(dp(8), dp(8), dp(8), dp(8));
        addPressZoom(row, 1.018f);
        row.setOnClickListener(v -> {
            if (player == null) return;
            if (playlistDialog != null) playlistDialog.dismiss();
            streaming.stop();
            if (selected) player.toggle();
            else player.select(player.tracks.indexOf(uri));
        });
        row.setOnLongClickListener(v -> {
            present(panel(title)
                .setMessage("Remove from Echofern? The original file stays on your device.")
                .setNegativeButton("Cancel", null)
                .setPositiveButton("Remove", (d, k) -> {
                    if (player != null) {
                        player.remove(uri);
                        renderActiveTab();
                    }
                }).create());
            return true;
        });

        ImageView thumb = new ImageView(this);
        thumb.setBackground(tileGradient(Math.abs(title.hashCode()), 10));
        if (cov != null) {
            thumb.setImageBitmap(cov);
            thumb.setScaleType(ImageView.ScaleType.CENTER_CROP);
        } else {
            thumb.setImageBitmap(icon(selected ? "Wave" : "Music"));
            thumb.setPadding(dp(8), dp(8), dp(8), dp(8));
        }
        row.addView(thumb, new LinearLayout.LayoutParams(dp(44), dp(44)));

        LinearLayout meta = box(true);
        meta.setPadding(dp(10), 0, dp(6), 0);
        TextView t1 = label(title, 14.5f, false, selected ? accentColor() : Color.WHITE);
        t1.setTypeface(bodySemiBold);
        singleLine(t1);
        String sub = artist + (dur != null && dur > 0 ? "  \u00b7  " + clock(dur.intValue()) : "");
        TextView t2 = label(sub, 12f, false, 0xbcdbf2FF);
        singleLine(t2);
        meta.addView(t1);
        meta.addView(t2);
        row.addView(meta, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

        ImageButton star = new ImageButton(this);
        star.setImageBitmap(icon("Heart"));
        star.setScaleType(ImageView.ScaleType.FIT_CENTER);
        star.setPadding(dp(10), dp(10), dp(10), dp(10));
        star.setContentDescription(heart ? "Unfavorite" : "Favorite");
        star.setBackground(ripple(heart ? activePill(18) : glassPanel(0x55, 0x88, 18, 0x2cffffff), heart));
        addPressZoom(star, 1.09f);
        star.setOnClickListener(v -> {
            if (player != null) {
                player.toggleHeart(uri);
                renderActiveTab();
            }
        });
        row.addView(star, new LinearLayout.LayoutParams(dp(38), dp(38)));

        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.topMargin = dp(6);
        row.setLayoutParams(lp);
        return row;
    }

    private List<Uri> filteredTracks(boolean heartsOnly, boolean recentOnly, String filter) {
        List<Uri> out = new ArrayList<>();
        if (player == null) return out;
        String q = filter == null ? "" : filter.trim().toLowerCase(Locale.ROOT);
        if (recentOnly) {
            for (String key : player.recentUris) {
                Uri u = Uri.parse(key);
                if (player.tracks.contains(u)) out.add(u);
            }
            return out;
        }
        for (Uri uri : player.tracks) {
            if (heartsOnly && !player.isHearted(uri)) continue;
            if (!q.isEmpty()) {
                String t = player.titles.getOrDefault(uri, "").toLowerCase(Locale.ROOT);
                String a = player.artists.getOrDefault(uri, "").toLowerCase(Locale.ROOT);
                if (!t.contains(q) && !a.contains(q)) continue;
            }
            out.add(uri);
        }
        return out;
    }

    private void refresh() {
        if (miniTitle == null || fullTitle == null) return;
        boolean hasPlayer = (player != null);
        boolean playing = hasPlayer && player.playing();
        Bitmap cov = hasPlayer ? player.cover() : null;
        String t = hasPlayer ? player.title() : "Not Playing";
        String a = hasPlayer ? player.artist() : "Echofern";
        String al = hasPlayer ? player.album() : THEMES[theme];

        boolean online = streaming.active();
        if (online) {
            SpotifySync.TrackItem song = streaming.track;
            playing = streaming.playing;
            cov = spotify.getCachedArt(song.coverUrl);
            t = song.title;
            a = song.artist;
            al = (streaming.embedded() ? "Spotify" : "Spotify Connect") + " · " + song.album;
        }
        for (View button : new View[]{fullHeart, fullRepeat, fullShuffle})
            button.setVisibility(online ? View.INVISIBLE : View.VISIBLE);
        miniTitle.setText(t);
        miniSub.setText(online || hasPlayer && player.current() != null ? a : "Tap to open player");
        miniPlay.setImageBitmap(icon(playing ? "Pause" : "Play"));
        miniPlay.setContentDescription(playing ? "Pause" : "Play");
        if (cov != null) {
            miniArt.setImageBitmap(cov);
            miniArt.setPadding(0, 0, 0, 0);
            miniArt.setScaleType(ImageView.ScaleType.CENTER_CROP);
        } else {
            miniArt.setImageBitmap(icon(playing ? "Wave" : "Music"));
            miniArt.setPadding(dp(7), dp(7), dp(7), dp(7));
            miniArt.setScaleType(ImageView.ScaleType.FIT_CENTER);
        }

        fullTitle.setText(t);
        fullArtist.setText(a);
        fullAlbum.setText(al);
        fullPlay.setImageBitmap(icon(playing ? "Pause" : "Play"));
        fullPlay.setContentDescription(playing ? "Pause" : "Play");
        if (cov != null) {
            fullArt.setImageBitmap(cov);
            fullArt.setPadding(0, 0, 0, 0);
            fullArt.setScaleType(ImageView.ScaleType.CENTER_CROP);
        } else {
            fullArt.setImageBitmap(icon(playing ? "Wave" : "Music"));
            fullArt.setPadding(dp(36), dp(36), dp(36), dp(36));
            fullArt.setScaleType(ImageView.ScaleType.FIT_CENTER);
        }
        boolean hearted = hasPlayer && player.isHearted(player.current());
        fullHeart.setBackground(ripple(hearted ? activePill(23) : glassPanel(0x70, 0xaa, 23, 0x32ffffff), hearted));
        boolean shuf = hasPlayer && player.shuffle;
        boolean rep = hasPlayer && player.repeat;
        fullShuffle.setBackground(ripple(shuf ? activePill(23) : glassPanel(0x70, 0xaa, 23, 0x32ffffff), shuf));
        fullRepeat.setBackground(ripple(rep ? activePill(23) : glassPanel(0x70, 0xaa, 23, 0x32ffffff), rep));
        fullSeek.setEnabled(online ? streaming.track.durationMs > 0 : hasPlayer && player.ready);
        if (!online && (!hasPlayer || !player.ready)) {
            miniBar.setProgress(0);
            fullSeek.setProgress(0);
            fullElapsed.setText("0:00");
            fullRemaining.setText("-0:00");
        }
        if (localStatus != null && hasPlayer && !player.error.isEmpty()) {
            localStatus.setText(player.error);
        }
    }

    private void openOnline(boolean spotify, String termRaw) {
        String term = Uri.encode(termRaw == null ? "" : termRaw.trim());
        String url = spotify
            ? "https://open.spotify.com/search/" + term
            : (term.isEmpty() ? "https://www.youtube.com/" : "https://www.youtube.com/results?search_query=" + term);
        try {
            startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url)));
        } catch (ActivityNotFoundException e) {
            Toast.makeText(this, "Install a browser to open this service.", Toast.LENGTH_SHORT).show();
        }
    }

    private void pickFiles() {
        Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT)
            .addCategory(Intent.CATEGORY_OPENABLE)
            .setType("audio/*")
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION)
            .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true);
        try {
            startActivityForResult(i, 7);
        } catch (ActivityNotFoundException e) {
            Toast.makeText(this, "No file picker available.", Toast.LENGTH_SHORT).show();
        }
    }

    protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request == GoogleMusic.REQUEST) { google.result(result, data); return; }
        if (request != 7 || result != RESULT_OK || data == null) return;
        if (player == null) pendingFiles = data;
        else importFiles(data);
    }

    private void importFiles(Intent data) {
        ClipData clip = data.getClipData();
        for (int i = 0; i < (clip == null ? 1 : clip.getItemCount()); i++) {
            Uri uri = clip == null ? data.getData() : clip.getItemAt(i).getUri();
            if (uri == null || !"content".equals(uri.getScheme())) continue;
            try {
                getContentResolver().takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION);
                player.add(uri);
            } catch (SecurityException e) {
                Toast.makeText(this, "Choose a file with persistent read access.", Toast.LENGTH_SHORT).show();
            }
        }
        player.save();
        activeTab = TAB_LOCAL;
        localHeartsOnly = false;
        buildShell();
    }

    private List<YtSync.Candidate> localCandidates() {
        List<YtSync.Candidate> pool = new ArrayList<>();
        if (player == null) return pool;
        for (Uri u : player.tracks) {
            pool.add(new YtSync.Candidate(
                u.toString(),
                player.titles.getOrDefault(u, ""),
                player.artists.getOrDefault(u, ""),
                "",
                true,
                true
            ));
        }
        return pool;
    }

    AlertDialog.Builder panel(String title) {
        LinearLayout heading = box(false);
        heading.setGravity(Gravity.CENTER_VERTICAL);
        heading.setPadding(dp(20), dp(18), dp(20), dp(8));
        String icon = title.equals("YT Sync") ? "Wave" : title.startsWith("Echofern") ? "Download"
            : title.contains("Spotify") ? "Music" : "Library";
        heading.addView(iconView(icon, 28), new LinearLayout.LayoutParams(dp(28), dp(28)));
        TextView caption = label(title, 18f, true, Color.WHITE);
        caption.setPadding(dp(10), 0, 0, 0);
        heading.addView(caption);
        return new AlertDialog.Builder(this).setCustomTitle(heading);
    }

    AlertDialog present(AlertDialog dialog) {
        dialog.getWindow().setBackgroundDrawable(
            new InsetDrawable(glassPanel(0xf5, 0xff, 22, 0x66ffffff), dp(12)));
        dialog.show();
        for (int which : new int[]{DialogInterface.BUTTON_POSITIVE,
                DialogInterface.BUTTON_NEGATIVE, DialogInterface.BUTTON_NEUTRAL}) {
            Button button = dialog.getButton(which);
            if (button == null) continue;
            boolean primary = which == DialogInterface.BUTTON_POSITIVE;
            button.setAllCaps(false);
            button.setTypeface(bodySemiBold);
            button.setTextSize(13f);
            button.setTextColor(primary ? inkColor() : Color.WHITE);
            button.setMinHeight(dp(48));
            button.setBackground(new InsetDrawable(ripple(primary ? activePill(18)
                : glassPanel(0x99, 0xc0, 18, 0x55ffffff), primary), dp(4)));
            button.setPadding(dp(14), 0, dp(14), 0);
        }
        return dialog;
    }

    private void addSyncField(LinearLayout body, EditText field) {
        field.setTypeface(bodyFont);
        field.setTextSize(14f);
        field.setTextColor(Color.WHITE);
        field.setHintTextColor(0xcddbf2ff);
        field.setBackground(glassPanel(0xb0, 0xcd, 14, 0x55ffffff));
        field.setPadding(dp(12), dp(10), dp(12), dp(10));
        field.setMinHeight(dp(46));
        LinearLayout.LayoutParams size = new LinearLayout.LayoutParams(-1, -2);
        size.setMargins(0, dp(8), 0, dp(8));
        body.addView(field, size);
    }

    private void showSpotifyDialog() {
        LinearLayout body = box(true);
        body.setPadding(dp(20), dp(10), dp(20), dp(6));
        body.addView(label(spotify.lastStatus, 13f, false, Color.WHITE));
        EditText idInput = new EditText(this);
        idInput.setSingleLine();
        idInput.setHint("Spotify client ID");
        idInput.setText(spotify.getClientId());
        addSyncField(body, idInput);
        body.addView(label("Redirect URI: " + SpotifySync.REDIRECT_URI, 11f, false, 0xbcdbf2FF));

        body.addView(label("Full playback requires Spotify Premium and a compatible device. You can also use Spotify Connect.", 13f, false, Color.WHITE));
        ScrollView scroll = new ScrollView(this);
        scroll.addView(body);
        AlertDialog.Builder b = panel("Spotify Sync")
            .setView(scroll)
            .setNegativeButton("Close", null);
        if (spotify.isConnected()) {
            b.setNeutralButton("Disconnect", (d, w) -> {
                streaming.stop();
                spotify.disconnect();
                queryGeneration++;
                recentCatalog.clear();
                catalogResults = Collections.emptyList();
                catalogSearching = false;
                renderActiveTab();
            });
        }
        if (spotify.canControl()) {
            b.setPositiveButton("Sync now", (d, w) -> {
                Toast.makeText(this, "Syncing Spotify library\u2026", Toast.LENGTH_SHORT).show();
                ioPool.execute(() -> {
                    try {
                        spotify.syncLibrary();
                        handler.post(() -> {
                            Toast.makeText(this, "Synced: " + spotify.lastStatus, Toast.LENGTH_LONG).show();
                            renderActiveTab();
                        });
                    } catch (Exception e) {
                        handler.post(() -> Toast.makeText(this, "Sync failed: " + e.getMessage(), Toast.LENGTH_LONG).show());
                    }
                });
            });
        } else {
            b.setPositiveButton(spotify.isConnected() ? "Reconnect" : "Connect", (d, w) -> {
                String cid = idInput.getText().toString().trim();
                if (cid.isEmpty()) {
                    Toast.makeText(this, "Paste your Spotify App Client ID first.", Toast.LENGTH_SHORT).show();
                    return;
                }
                try {
                    Uri auth = spotify.buildAuthUri(cid);
                    startActivity(new Intent(Intent.ACTION_VIEW, auth));
                } catch (Exception e) {
                    Toast.makeText(this, "Could not start sign-in: " + e.getMessage(), Toast.LENGTH_SHORT).show();
                }
            });
        }
        present(b.create());
    }

    private void showYtSyncDialog() {
        LinearLayout body = box(true);
        body.setPadding(dp(20), dp(10), dp(20), dp(6));
        ScrollView scroll = new ScrollView(this);
        scroll.addView(body);
        AlertDialog dialog = panel("YT Sync")
            .setView(scroll).setNegativeButton("Done", null).create();
        body.addView(label(syncing ? "Matching songs…" : ytSync.lastMessage, 13f, false, Color.WHITE));
        body.addView(label("Sync music from your playlists and liked videos. Your YouTube library stays unchanged.", 13f, false, 0xffdbf2ff));
        Button connect = pillButton(google.connected() ? "Sync Google playlists" : "Connect Google", true, () -> {
            dialog.dismiss();
            google.authorize(true, token -> syncLists(token, null, null, null, true));
        });
        connect.setEnabled(!syncing && !google.busy());
        LinearLayout.LayoutParams connectSize = new LinearLayout.LayoutParams(-1, dp(46));
        connectSize.setMargins(0, dp(14), 0, dp(14));
        body.addView(connect, connectSize);
        if (google.connected()) {
            Switch auto = new Switch(this);
            auto.setText("Auto-sync every 15 min while open");
            auto.setMinHeight(dp(48));
            auto.setChecked(!ytSync.paused);
            auto.setOnCheckedChangeListener((v, enabled) -> ytSync.setPaused(!enabled));
            body.addView(auto);
            body.addView(pillButton("Disconnect Google", false, () -> {
                syncGeneration++;
                google.disconnect();
                dialog.dismiss();
                notice("Disconnected. Your local playlists are still available.");
            }));
        }
        body.addView(label("Or paste a link or list of songs", 14f, true, Color.WHITE));
        EditText input = new EditText(this);
        input.setHint("Playlist link or Artist - Song");
        input.setMinLines(3);
        input.setMaxLines(5);
        addSyncField(body, input);

        EditText keyInput = new EditText(this);
        keyInput.setSingleLine();
        keyInput.setHint("API key for public links (optional)");
        keyInput.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
        keyInput.setVisibility(google.connected() ? View.GONE : View.VISIBLE);
        keyInput.setText(ytSync.getApiKey());
        addSyncField(body, keyInput);

        body.addView(pillButton("Import songs", false, () -> {
            String raw = input.getText().toString().trim();
            if (raw.isEmpty()) { input.setError("Paste a playlist or song titles"); return; }
            ytSync.setApiKey(keyInput.getText().toString().trim());
            dialog.dismiss();
            refreshYoutube(YtSync.extractPlaylistId(raw), raw, null);
        }));
        present(dialog);
    }

    private void refreshYoutube(String list, String raw, YtSync.Snapshot previous) {
        if (syncing || google.busy()) { notice("A sync is already running."); return; }
        if (list != null && (google.connected() || ytSync.getApiKey().isEmpty())) {
            google.authorize(true, token -> syncLists(token, list, raw, previous, true));
        } else syncLists(null, list, raw, previous, true);
    }

    // Null input requests account discovery. A link refreshes only that playlist.
    private void syncLists(String token, String list, String raw, YtSync.Snapshot previous, boolean manual) {
        if (syncing || isDestroyed()) return;
        syncing = true;
        int generation = ++syncGeneration;
        List<YtSync.Candidate> local = localCandidates();
        YtSync.Pages api = YtSync.youtube(token, ytSync.getApiKey());
        if (manual) notice("Checking songs…");
        ioPool.execute(() -> {
            int failed = 0, completed = 0;
            String message = "No music playlists found.";
            try {
                Map<String,String> names = new LinkedHashMap<>();
                if (raw == null) {
                    names.putAll(YtSync.accountLists(api));
                    for (YtSync.Snapshot saved : ytSync.snapshots)
                        if (!saved.id.startsWith("manual-") && !saved.id.startsWith("mix-"))
                            names.putIfAbsent(saved.id, saved.name);
                } else if (previous != null) names.put(previous.id, previous.name);
                else if (list == null) names.put("manual-" + System.currentTimeMillis(), "Imported list");
                else names.put(list, "YT " + list.substring(0, Math.min(8, list.length())));
                for (Map.Entry<String,String> item : names.entrySet()) {
                    if (generation != syncGeneration) break;
                    try {
                        List<YtSync.Entry> entries = new ArrayList<>();
                        if (raw == null || list != null) entries = YtSync.fetchPlaylistItems(item.getKey(), api);
                        else if (previous == null) entries = YtSync.parseLines(raw);
                        else for (YtSync.MatchedRow row : previous.rows) entries.add(row.entry);
                        if (generation != syncGeneration) break;
                        matchList(item.getKey(), item.getValue(), entries, new ArrayList<>(local), generation);
                        completed++;
                        message = ytSync.lastMessage;
                        if (manual && names.size() > 1) handler.post(() -> {
                            if (generation == syncGeneration && activeTab == TAB_LIBRARY) renderActiveTab();
                        });
                    } catch (Exception e) { failed++; }
                }
                if (names.size() > 1 || failed > 0)
                    message = completed + " playlists checked · " + failed + " failed"
                        + (failed > 0 ? ". Check access and retry." : "");
            } catch (Exception e) { message = "YouTube sync failed. Check access and retry."; }
            final String result = message;
            handler.post(() -> {
                syncing = false;
                if (generation != syncGeneration) return;
                if (token != null) nextGoogleCheck = SystemClock.elapsedRealtime() + SYNC_INTERVAL;
                ytSync.lastMessage = result;
                if (manual) notice(result);
                if (activeTab == TAB_LIBRARY || manual) renderActiveTab();
            });
        });
    }

    private void matchList(String id, String name, List<YtSync.Entry> entries,
                           List<YtSync.Candidate> pool, int generation) {
        pool.addAll(spotify.asCandidates());
        Set<String> existing = new HashSet<>();
        for (YtSync.Snapshot saved : ytSync.snapshots)
            for (YtSync.MatchedRow r : saved.rows) {
                if (r.match != null && !r.match.isLocal) pool.add(r.match);
                if (r.match != null && saved.id.equals(id)) existing.add(r.entry.id);
            }
        Map<String,YtSync.Candidate> firstSongs = new ConcurrentHashMap<>();
        if (spotify.isConnected()) {
            List<YtSync.Entry> missing = new ArrayList<>();
            for (YtSync.Entry e : entries) if (!existing.contains(e.id)) missing.add(e);
            if (!missing.isEmpty()) findMissing(missing, pool, firstSongs, generation);
        }
        if (generation == syncGeneration) ytSync.syncEntries(id, name, entries, pool, firstSongs);
    }

    // Only send unresolved queries. Stop new lookups on an API error, and
    // retain the local results when offline or rate limited.
    private void findMissing(List<YtSync.Entry> entries, List<YtSync.Candidate> pool,
                             Map<String,YtSync.Candidate> firstSongs, int generation) {
        Set<String> unique = new LinkedHashSet<>();
        for (YtSync.MatchedRow r : YtSync.learnMatches(entries, pool, ytSync.snapshots)) {
            if (r.match == null) {
                String q = YtSync.buildQuery(r.entry);
                if (q != null) unique.add(q);
            }
        }
        if (unique.isEmpty()) return;
        ConcurrentLinkedQueue<String> queries = new ConcurrentLinkedQueue<>(unique);
        ExecutorService workers = Executors.newFixedThreadPool(3);
        List<Future<?>> jobs = new ArrayList<>();
        try {
            for (int i=0; i<3; i++) jobs.add(workers.submit(() -> {
                String q;
                while (!Thread.currentThread().isInterrupted() && spotify.isConnected() && generation == syncGeneration
                        && (q = queries.poll()) != null) {
                    try {
                        List<SpotifySync.TrackItem> songs = spotify.searchCatalog(q);
                        for (SpotifySync.TrackItem t : songs) {
                            if (t.uri == null || !t.uri.startsWith("spotify:track:") || t.uri.length() <= 14) continue;
                            firstSongs.put(q, new YtSync.Candidate(t.uri, t.title, t.artist, t.coverUrl, false, true));
                            break;
                        }
                    } catch (Exception unavailable) { queries.clear(); break; }
                }
            }));
            for (Future<?> job : jobs) job.get();
        } catch (InterruptedException interrupted) {
            Thread.currentThread().interrupt();
            throw new CancellationException();
        } catch (ExecutionException failure) {
            throw new IllegalStateException(failure);
        } finally {
            workers.shutdownNow();
        }
    }
}
