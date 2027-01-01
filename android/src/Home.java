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

public final class Home extends Activity {
    private static final int[] SKY = {0xff153e78,0xff084843,0xff802c29};
    private static final int[] SEA = {0xff1094b7,0xff34764f,0xffd36d3c};
    private static final int[] ACCENT = {0xff8ceaff,0xffb8f4aa,0xffffd898};
    private static final int[] INK = {0xff092340,0xff0d3027,0xff472323};
    private static final String[] THEMES = {"Studio 95","Pine Bay","Sunset FM"};
    private final Map<String,Bitmap> art = new HashMap<>();
    private final List<Uri> visible = new ArrayList<>();
    private Player player;
    private Intent pendingFiles;
    private int theme;
    private boolean liked;
    private Typeface pixel;
    private EditText query;
    private ListView tracks;
    private TextView status, now, time;
    private ImageButton play, shuffle, repeat;
    private Button library, hearts;
    private SeekBar progress;
    private LinearLayout empty;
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
        public void onServiceDisconnected(ComponentName name) { player = null; refresh(); }
    };
    private final Runnable tick = new Runnable() {
        public void run() {
            if (player != null && player.ready) {
                int length = player.audio.getDuration(), at = player.audio.getCurrentPosition();
                progress.setMax(Math.max(1,length));
                if (!progress.isPressed()) progress.setProgress(at);
                time.setText(clock(at)+" / "+clock(length));
            }
            handler.postDelayed(this,500);
        }
    };
    private String clock(int ms) { return String.format(Locale.ROOT,"%d:%02d",ms/60000,Math.max(ms,0)/1000%60); }
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        pixel = Typeface.createFromAsset(getAssets(),"Monocraft.otf");
        theme = getPreferences(0).getInt("theme",0);
        build("");
        bindService(new Intent(this,Player.class),link,BIND_AUTO_CREATE);
    }
    protected void onResume() { super.onResume(); handler.post(tick); }
    protected void onPause() { handler.removeCallbacks(tick); super.onPause(); }
    protected void onDestroy() {
        if (player != null) player.notifyUI = null;
        unbindService(link);
        super.onDestroy();
    }
    private int dp(int v) { return Math.round(v*getResources().getDisplayMetrics().density); }
    private Bitmap icon(String name) {
        if (!art.containsKey(name)) {
            try (InputStream s = getAssets().open(name+".png")) { art.put(name, BitmapFactory.decodeStream(s)); }
            catch (IOException e) { throw new IllegalStateException(e); }
        }
        return art.get(name);
    }
    private GradientDrawable glass(boolean on, int radius) {
        int ink = INK[theme] & 0xffffff;
        GradientDrawable shape = new GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM,
            on ? new int[]{0xffe8ffff,ACCENT[theme]} : new int[]{0xa0000000|ink,0xdd000000|ink});
        shape.setCornerRadius(dp(radius));
        shape.setStroke(dp(1),on ? Color.WHITE : 0x42ffffff);
        return shape;
    }
    private void tint(View v, boolean on) {
        v.setBackground(new RippleDrawable(ColorStateList.valueOf(0x50ffffff),glass(on,15),null));
        if (v instanceof TextView) ((TextView)v).setTextColor(on ? INK[theme] : Color.WHITE);
        v.setSelected(on);
    }
    private LinearLayout box(boolean vertical) {
        LinearLayout l = new LinearLayout(this);
        l.setOrientation(vertical ? LinearLayout.VERTICAL : LinearLayout.HORIZONTAL);
        l.setGravity(Gravity.CENTER_VERTICAL);
        return l;
    }
    private void put(LinearLayout box, View v, int width, int height, int margin) {
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(width>0?dp(width):width,height>0?dp(height):height,
            width==0 || height==0 ? 1f : 0f);
        if (box.getOrientation()==LinearLayout.VERTICAL) p.topMargin=dp(margin);
        else p.leftMargin=dp(margin);
        box.addView(v,p);
    }
    private TextView label(String name, int size, boolean mono) {
        TextView t = new TextView(this);
        t.setText(name);
        t.setTextColor(Color.WHITE);
        t.setTextSize(size);
        t.setGravity(Gravity.CENTER_VERTICAL);
        if (mono) t.setTypeface(pixel);
        return t;
    }
    private void line(TextView t) { t.setSingleLine(true); t.setEllipsize(TextUtils.TruncateAt.END); }
    private ImageButton tile(String asset,String hint, Runnable f) {
        ImageButton b = new ImageButton(this);
        b.setImageBitmap(icon(asset));
        b.setScaleType(ImageView.ScaleType.FIT_CENTER);
        b.setPadding(dp(11),dp(11),dp(11),dp(11));
        b.setContentDescription(hint);
        tint(b,false);
        b.setOnClickListener(v -> f.run());
        return b;
    }
    private Button button(String text, Runnable action) {
        Button b = new Button(this);
        b.setText(text);
        b.setAllCaps(false);
        b.setTextSize(14);
        b.setPadding(dp(5),0,dp(5),0);
        b.setMinWidth(0);
        tint(b,false);
        b.setOnClickListener(v -> action.run());
        return b;
    }
    private void build(String filter) {
        LinearLayout root = new LinearLayout(this) {
            final Paint brush = new Paint();
            protected void onDraw(Canvas c) {
                super.onDraw(c);
                int w = getWidth(), h = getHeight(), u = dp(4);
                brush.setColor(0x11ffffff);
                for (int x=0;x<w;x+=u*6) c.drawLine(x,0,x,h,brush);
                for (int y=0;y<h;y+=u*6) c.drawLine(0,y,w,y,brush);
                brush.setColor(0x54ffffff);
                for (int j=0;j<5;j++) {
                    float x = w*(j%2==0?.64f:.04f), y = h*(.09f+j*.19f);
                    for (int k=0;k<4;k++) c.drawRect(x+k*3*u,y-k*u,x+(23-k*3)*u,y+(1-k)*u,brush);
                }
                brush.setAlpha(120);
                for (int j=0;j<8;j++) {
                    int x = (j*dp(137)+dp(27))%w, y = h*(10+j*11)/100;
                    c.drawBitmap(icon(new String[]{"Star","Heart","Wave","Music"}[j%4]),null,new Rect(x,y,x+dp(18),y+dp(18)),brush);
                }
            }
        };
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackground(new GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM,new int[]{SKY[theme],SEA[theme]}));
        root.setWillNotDraw(false);
        root.setOnApplyWindowInsetsListener((v,wi)->{
            int x=dp(14);
            if (Build.VERSION.SDK_INT>=30) {
                Insets i=wi.getInsets(WindowInsets.Type.systemBars()|WindowInsets.Type.displayCutout()|WindowInsets.Type.ime());
                v.setPadding(x+i.left,i.top+dp(8),x+i.right,i.bottom+dp(10));
            } else v.setPadding(x,dp(6),x,dp(8));
            return wi;
        });
        LinearLayout head = box(false);
        ImageView logo = new ImageView(this);
        logo.setImageResource(getApplicationInfo().icon);
        put(head,logo,44,44,0);
        put(head,label("Echofern",23,true),0,48,8);
        Button palette = button(THEMES[theme],()->{
            theme=(theme+1)%THEMES.length;
            getPreferences(0).edit().putInt("theme",theme).apply();
            build(query.getText().toString());
            refresh();
        });
        palette.setContentDescription("Change theme, "+THEMES[theme]);
        put(head,palette,100,48,4);
        put(root,head,-1,-2,0);
        query = new EditText(this);
        query.setSingleLine();
        query.setHint("Search music");
        query.setHintTextColor(0xccffffff);
        query.setTextColor(Color.WHITE);
        query.setTextSize(16);
        query.setBackground(glass(false,18));
        query.setPadding(dp(16),0,dp(12),0);
        query.setText(filter);
        query.setImeOptions(EditorInfo.IME_ACTION_SEARCH);
        query.setOnEditorActionListener((v,a,e)->{ if(a==EditorInfo.IME_ACTION_SEARCH){ online(true);return true; }return false; });
        query.addTextChangedListener(new TextWatcher() {
            public void beforeTextChanged(CharSequence s,int start,int count,int after) {}
            public void onTextChanged(CharSequence s,int start,int before,int count) {}
            public void afterTextChanged(Editable s) { refresh(); }
        });
        put(root,query,-1,50,12);
        LinearLayout providers = box(false);
        put(providers,button("Open Spotify ↗",()->online(true)),0,48,0);
        put(providers,button("Open YouTube ↗",()->online(false)),0,48,8);
        put(root,providers,-1,-2,8);
        LinearLayout bar = box(false);
        library=button("Library",()->{ liked=false; refresh(); });
        hearts=button("Favorites",()->{ liked=true; refresh(); });
        put(bar,library,0,48,0); put(bar,hearts,0,48,6);
        put(bar,tile("Folder","Add audio files",this::pick),50,48,6);
        put(root,bar,-1,-2,14);
        status=label("",13,false);
        put(root,status,-1,-2,6);
        empty = box(true);
        empty.setGravity(Gravity.CENTER);
        empty.setBackground(glass(false,22));
        ImageView music = new ImageView(this);
        music.setImageBitmap(icon("Music"));
        put(empty,music,66,66,0);
        TextView hint = label("Your music, here",18,true);
        put(empty,hint,-2,-2,12);
        Button add = button("Add audio files",this::pick);
        tint(add,true); put(empty,add,168,50,14);
        put(root,empty,-1,0,8);
        tracks=new ListView(this);
        tracks.setBackground(glass(false,20));
        tracks.setDivider(new ColorDrawable(0x24ffffff));
        tracks.setDividerHeight(dp(1));
        tracks.setAdapter(new BaseAdapter() {
            public int getCount() { return visible.size(); }
            public Object getItem(int i) { return visible.get(i); }
            public long getItemId(int i) { return i; }
            public View getView(int i, View old, ViewGroup parent) {
                Uri uri = visible.get(i);
                String title = player.titles.get(uri);
                boolean heart = player.hearts.contains(uri.toString());
                boolean selected = uri.equals(player.current());
                LinearLayout row=box(false);
                row.setPadding(dp(9),dp(7),dp(9),dp(7));
                ImageView thumb = new ImageView(Home.this);
                thumb.setImageBitmap(icon(selected?"Wave":"Music"));
                thumb.setBackground(glass(selected,10));
                thumb.setPadding(dp(6),dp(6),dp(6),dp(6));
                put(row,thumb,42,42,0);
                TextView titleView=label(title,16,false);
                if (selected) titleView.setTextColor(ACCENT[theme]);
                line(titleView);
                put(row,titleView,0,48,10);
                ImageButton star=tile("Heart",heart?"Unfavorite":"Favorite",()->{
                    if (heart) player.hearts.remove(uri.toString()); else player.hearts.add(uri.toString());
                    player.save();
                });
                tint(star,heart);
                put(row,star,48,48,5);
                row.setOnClickListener(v->{ if(selected) player.toggle(); else player.select(player.tracks.indexOf(uri)); });
                row.setOnLongClickListener(v->{
                    new AlertDialog.Builder(Home.this).setTitle(title).setMessage("Remove from Echofern? The original file stays on your device.")
                        .setNegativeButton("Cancel",null).setPositiveButton("Remove",(d,k)->player.remove(uri)).show();
                    return true;
                });
                return row;
            }
        });
        put(root,tracks,-1,0,8);
        LinearLayout dock = box(true);
        dock.setBackground(glass(false,24));
        dock.setPadding(dp(10),dp(8),dp(10),dp(10));
        LinearLayout caption = box(false);
        now=label("Nothing playing",15,true); line(now);
        time=label("0:00 / 0:00",12,false);
        put(caption,now,0,26,4); put(caption,time,-2,26,5);
        put(dock,caption,-1,-2,0);
        progress=new SeekBar(this);
        progress.setProgressTintList(ColorStateList.valueOf(ACCENT[theme]));
        progress.setThumbTintList(ColorStateList.valueOf(ACCENT[theme]));
        progress.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            public void onProgressChanged(SeekBar b,int v,boolean from) { if(from && player!=null && player.ready) player.audio.seekTo(v); }
            public void onStartTrackingTouch(SeekBar b) {}
            public void onStopTrackingTouch(SeekBar b) {}
        });
        put(dock,progress,-1,40,0);
        LinearLayout controls = box(false);
        shuffle=tile("Shuffle","Shuffle",()->{player.shuffle=!player.shuffle;refresh();});
        repeat=tile("Repeat","Repeat one",()->{player.repeat=!player.repeat;refresh();});
        play=tile("Play","Play",()->{if(player.tracks.isEmpty()) pick(); else player.toggle();});
        tint(play,true);
        put(controls,shuffle,0,48,0);
        put(controls,tile("SkipBack","Previous",()->player.skip(-1)),0,48,5);
        put(controls,play,0,54,5);
        put(controls,tile("SkipForward","Next",()->player.skip(1)),0,48,5);
        put(controls,repeat,0,48,5);
        put(dock,controls,-1,-2,0);
        put(root,dock,-1,-2,10);
        root.setFocusableInTouchMode(true);
        root.requestFocus();
        setContentView(root);
        refresh();
    }
    private void refresh() {
        ViewGroup keys=(ViewGroup)play.getParent();
        for (int i=0;i<keys.getChildCount();i++) keys.getChildAt(i).setEnabled(player!=null);
        if (player==null) return;
        String text=query.getText().toString().trim().toLowerCase(Locale.ROOT);
        visible.clear();
        for (Uri uri:player.tracks)
            if ((!liked || player.hearts.contains(uri.toString())) && player.titles.get(uri).toLowerCase(Locale.ROOT).contains(text)) visible.add(uri);
        ((BaseAdapter)tracks.getAdapter()).notifyDataSetChanged();
        tracks.setVisibility(visible.isEmpty()?View.GONE:View.VISIBLE);
        empty.setVisibility(visible.isEmpty()?View.VISIBLE:View.GONE);
        ((TextView)empty.getChildAt(1)).setText(!text.isEmpty()?"No local matches":liked?"No favorites yet":"Your music, here");
        status.setText(!player.error.isEmpty()?player.error:visible.size()==1?"1 local track":visible.size()+" local tracks");
        tint(library,!liked); tint(hearts,liked);
        tint(shuffle,player.shuffle); tint(repeat,player.repeat);
        now.setText(player.title());
        play.setImageBitmap(icon(player.playing()?"Pause":"Play"));
        play.setContentDescription(player.playing()?"Pause":"Play");
        progress.setEnabled(player.ready);
        if (!player.ready) { progress.setProgress(0); time.setText("0:00 / 0:00"); }
    }
    private void online(boolean spotify) {
        String term=Uri.encode(query.getText().toString().trim());
        String url=spotify?"https://open.spotify.com/search/"+term:term.isEmpty()?"https://www.youtube.com/":"https://www.youtube.com/results?search_query="+term;
        try { startActivity(new Intent(Intent.ACTION_VIEW,Uri.parse(url))); }
        catch (ActivityNotFoundException e) { toast("Install a browser to open this service."); }
    }
    private void toast(String message) { Toast.makeText(this,message,Toast.LENGTH_SHORT).show(); }
    private void pick() {
        Intent i=new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("audio/*")
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION|Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION).putExtra(Intent.EXTRA_ALLOW_MULTIPLE,true);
        try { startActivityForResult(i,7); }
        catch (ActivityNotFoundException e) { toast("No file picker available."); }
    }
    protected void onActivityResult(int request,int result,Intent data) {
        super.onActivityResult(request,result,data);
        if (request != 7 || result != RESULT_OK || data == null) return;
        if (player == null) pendingFiles = data;
        else importFiles(data);
    }
    private void importFiles(Intent data) {
        ClipData clip = data.getClipData();
        for (int i=0; i<(clip==null?1:clip.getItemCount());i++) {
            Uri uri=clip==null?data.getData():clip.getItemAt(i).getUri();
            if (uri==null || !"content".equals(uri.getScheme())) continue;
            try {
                getContentResolver().takePersistableUriPermission(uri,Intent.FLAG_GRANT_READ_URI_PERMISSION);
                player.add(uri);
            } catch (SecurityException e) { toast("Choose a file with persistent read access."); }
        }
        liked=false;
        query.setText("");
        player.save();
    }
}
