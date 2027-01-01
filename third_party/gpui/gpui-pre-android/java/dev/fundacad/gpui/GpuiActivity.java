package dev.fundacad.gpui;

import android.app.AlertDialog;
import android.app.NativeActivity;
import android.content.ActivityNotFoundException;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.graphics.Insets;
import android.graphics.Rect;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.system.ErrnoException;
import android.system.Os;
import android.text.InputType;
import android.util.DisplayMetrics;
import android.util.Log;
import android.view.DisplayCutout;
import android.view.KeyEvent;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;
import android.widget.FrameLayout;
import java.io.File;

/** The window GPUI draws in: full screen, with the keyboard, the file picker and links it cannot reach natively. */
public class GpuiActivity extends NativeActivity {
    static final String TAG = "gpui";
    /** As `Rotation` in java.rs. */
    private static final int AUTOMATIC = 0, LANDSCAPE = 1, PORTRAIT = 2;
    private static final String ROTATION = "rotation";
    private static final int COMMIT = 0, COMPOSE = 1, SETTLE = 2, DELETE = 3, KEY = 4;

    static native void onText(int kind, String text, int before, int after);

    static native void onKeyboard(int bottom);

    static native void onEdges(int left, int top, int right, int bottom);

    static native void onFont(float scale);

    static native void onFiles(int request, String paths);

    /** Returns the path of the app's copy, null when the document cannot be read. */
    static native String onPicked(String folder, String uri);

    static native void onWritten(String path);

    static native void onInstaller(int request, int answer, String why);

    private Keyboard keyboard;
    private Documents documents;
    private Installer installer;

    @Override
    protected void onCreate(Bundle state) {
        // The native main loop runs on a thread Rust starts, whose 2 MB of stack is a quarter of a desktop's.
        try {
            Os.setenv("RUST_MIN_STACK", "8388608", true);
            Os.setenv("FUNDACAD_APK", getPackageCodePath(), true);
        } catch (ErrnoException e) {
            Log.w(TAG, e);
        }
        // NativeActivity opens the library itself, which does not let Java find the native methods above.
        System.loadLibrary(libraryName());
        documents = new Documents(this);
        installer = new Installer(this, GpuiActivity::onInstaller);
        turn();
        super.onCreate(state);
        onFont(getResources().getConfiguration().fontScale);
        // Android 11 and newer tell GPUI the IME inset directly. Keep the surface at its full size so
        // the app can reveal the field without Android resizing it a second time.
        getWindow().setSoftInputMode(Build.VERSION.SDK_INT >= 30
                ? WindowManager.LayoutParams.SOFT_INPUT_ADJUST_NOTHING
                : WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
        keyboard = new Keyboard(this);
        addContentView(keyboard, new FrameLayout.LayoutParams(1, 1));
        getWindow().getDecorView().setOnApplyWindowInsetsListener((view, insets) -> {
            onKeyboard(keyboardHeight(insets));
            tellEdges(insets);
            return view.onApplyWindowInsets(insets);
        });
        fullScreen();
    }

    /** The rotation the app chose, kept here so that the next start asks for it before anything is drawn. */
    public void setRotation(int rotation) {
        getPreferences(MODE_PRIVATE).edit().putInt(ROTATION, rotation).apply();
        runOnUiThread(this::turn);
    }

    private void turn() {
        int wanted;
        switch (getPreferences(MODE_PRIVATE).getInt(ROTATION, AUTOMATIC)) {
            case LANDSCAPE:
                wanted = ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE;
                break;
            case PORTRAIT:
                wanted = ActivityInfo.SCREEN_ORIENTATION_SENSOR_PORTRAIT;
                break;
            case AUTOMATIC:
                wanted = phone()
                        ? ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
                        : ActivityInfo.SCREEN_ORIENTATION_FULL_USER;
                break;
            default:
                wanted = ActivityInfo.SCREEN_ORIENTATION_FULL_USER;
        }
        if (getRequestedOrientation() != wanted) {
            setRequestedOrientation(wanted);
        }
    }

    /** Goes by the whole screen, as a split leaves a tablet's app a phone's width. */
    @SuppressWarnings("deprecation")
    private boolean phone() {
        float density = getResources().getConfiguration().densityDpi / (float) DisplayMetrics.DENSITY_DEFAULT;
        int shortSide;
        if (Build.VERSION.SDK_INT >= 30) {
            Rect screen = getWindowManager().getMaximumWindowMetrics().getBounds();
            shortSide = Math.min(screen.width(), screen.height());
        } else {
            DisplayMetrics screen = new DisplayMetrics();
            getWindowManager().getDefaultDisplay().getRealMetrics(screen);
            shortSide = Math.min(screen.widthPixels, screen.heightPixels);
        }
        return shortSide / density < 600;
    }

    /** A turn, a fold, a split and the font size setting arrive here, as the manifest lists them all. */
    @Override
    public void onConfigurationChanged(Configuration now) {
        super.onConfigurationChanged(now);
        turn();
        onFont(now.fontScale);
    }

    private static void tellEdges(WindowInsets insets) {
        int left = 0, top = 0, right = 0, bottom = 0;
        if (Build.VERSION.SDK_INT >= 30) {
            Insets in = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
            left = in.left;
            top = in.top;
            right = in.right;
            bottom = in.bottom;
        } else {
            DisplayCutout cut = insets.getDisplayCutout();
            if (cut != null) {
                left = cut.getSafeInsetLeft();
                top = cut.getSafeInsetTop();
                right = cut.getSafeInsetRight();
                bottom = cut.getSafeInsetBottom();
            }
        }
        onEdges(left, top, right, bottom);
    }

    private String libraryName() {
        try {
            ActivityInfo info =
                    getPackageManager().getActivityInfo(getComponentName(), PackageManager.GET_META_DATA);
            return info.metaData.getString(META_DATA_LIB_NAME);
        } catch (PackageManager.NameNotFoundException e) {
            throw new IllegalStateException(e);
        }
    }

    private static int keyboardHeight(WindowInsets insets) {
        if (Build.VERSION.SDK_INT >= 30) {
            return insets.isVisible(WindowInsets.Type.ime()) ? insets.getInsets(WindowInsets.Type.ime()).bottom : 0;
        }
        Insets all = insets.getSystemWindowInsets();
        return all.bottom > insets.getStableInsetBottom() ? all.bottom : 0;
    }

    @SuppressWarnings("deprecation")
    private void fullScreen() {
        if (Build.VERSION.SDK_INT >= 30) {
            getWindow().setDecorFitsSystemWindows(false);
            WindowInsetsController bars = getWindow().getInsetsController();
            if (bars != null) {
                bars.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
                bars.hide(WindowInsets.Type.systemBars());
            }
            return;
        }
        getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                | View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                | View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);
    }

    @Override
    public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        if (focused) {
            fullScreen();
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        installer.resumed();
    }

    @Override
    protected void onPause() {
        installer.paused();
        super.onPause();
    }

    /** Back sends the app to the background. Closing it here would drop unsaved work. */
    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        moveTaskToBack(true);
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        documents.answered(request, result == RESULT_OK ? data : null);
    }

    public void showKeyboard() {
        runOnUiThread(() -> {
            keyboard.requestFocus();
            manager().showSoftInput(keyboard, 0);
        });
    }

    public void hideKeyboard() {
        runOnUiThread(() -> manager().hideSoftInputFromWindow(keyboard.getWindowToken(), 0));
    }

    public void restartKeyboard() {
        runOnUiThread(() -> manager().restartInput(keyboard));
    }

    private InputMethodManager manager() {
        return (InputMethodManager) getSystemService(Context.INPUT_METHOD_SERVICE);
    }

    public void showStartupError(String message, String close) {
        runOnUiThread(() -> {
            if (isFinishing() || isDestroyed()) return;
            try {
                new AlertDialog.Builder(this)
                        .setTitle(getApplicationInfo().loadLabel(getPackageManager()))
                        .setMessage(message)
                        .setPositiveButton(close, null)
                        .setOnDismissListener(dialog -> finish())
                        .show();
            } catch (WindowManager.BadTokenException error) {
                Log.w("GpuiActivity", "Cannot show the startup error", error);
                finish();
            }
        });
    }

    public void openUrl(String url) {
        start(new Intent(Intent.ACTION_VIEW, Uri.parse(url)));
    }

    public void pickFiles(int request, boolean many) {
        runOnUiThread(() -> documents.pick(request, many));
    }

    public void createFile(int request, String name) {
        runOnUiThread(() -> documents.create(request, name));
    }

    public String copyDocument(String uri, String path, boolean back) {
        return documents.copy(Uri.parse(uri), new File(path), back);
    }

    public String documentName(String uri) {
        return documents.name(Uri.parse(uri));
    }

    public void watchFolder(String path) {
        documents.watch(new File(path));
    }

    public void releaseDocument(String uri) {
        documents.release(Uri.parse(uri));
    }

    public String oldLinks() {
        return documents.oldLinks();
    }

    public void forgetOldLinks() {
        documents.forgetOldLinks();
    }

    public String ownApp() {
        return installer.own();
    }

    public String inspectApp(String path) {
        return installer.inspect(path);
    }

    public boolean installsAllowed() {
        return installer.allowed();
    }

    public boolean metered() {
        return installer.metered();
    }

    public void askInstalls(int request) {
        installer.askAllowed(request);
    }

    public void installApp(int request, String path) {
        installer.install(request, path);
    }

    public void shareFile(String path) {
        File file = new File(path);
        Intent send = new Intent(Intent.ACTION_SEND);
        send.setType("application/octet-stream");
        send.putExtra(Intent.EXTRA_STREAM, SharedFiles.uri(this, file));
        send.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        send.setClipData(android.content.ClipData.newRawUri(file.getName(), SharedFiles.uri(this, file)));
        start(Intent.createChooser(send, file.getName()));
    }

    private void start(Intent intent) {
        runOnUiThread(() -> {
            try {
                startActivity(intent);
            } catch (ActivityNotFoundException e) {
                Log.w(TAG, "nothing opens " + intent.getAction());
            }
        });
    }

    /** Takes the keyboard's focus, since the surface GPUI draws on is no text field to the system. */
    private static final class Keyboard extends View {
        Keyboard(Context context) {
            super(context);
            setFocusable(true);
            setFocusableInTouchMode(true);
        }

        @Override
        public boolean onCheckIsTextEditor() {
            return true;
        }

        @Override
        public InputConnection onCreateInputConnection(EditorInfo info) {
            info.inputType = InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS;
            info.imeOptions = EditorInfo.IME_ACTION_DONE | EditorInfo.IME_FLAG_NO_FULLSCREEN
                    | EditorInfo.IME_FLAG_NO_EXTRACT_UI;
            return new Connection(this);
        }
    }

    private static final class Connection extends BaseInputConnection {
        Connection(View view) {
            super(view, false);
        }

        @Override
        public boolean commitText(CharSequence text, int cursor) {
            onText(COMMIT, text.toString(), 0, 0);
            return true;
        }

        @Override
        public boolean setComposingText(CharSequence text, int cursor) {
            onText(COMPOSE, text.toString(), 0, 0);
            return true;
        }

        @Override
        public boolean finishComposingText() {
            onText(SETTLE, null, 0, 0);
            return true;
        }

        @Override
        public boolean deleteSurroundingText(int before, int after) {
            onText(DELETE, null, before, after);
            return true;
        }

        @Override
        public boolean performEditorAction(int action) {
            onText(COMMIT, "\n", 0, 0);
            return true;
        }

        @Override
        public boolean sendKeyEvent(KeyEvent event) {
            if (event.getAction() != KeyEvent.ACTION_DOWN) {
                return true;
            }
            switch (event.getKeyCode()) {
                case KeyEvent.KEYCODE_DEL:
                    onText(DELETE, null, 1, 0);
                    return true;
                case KeyEvent.KEYCODE_FORWARD_DEL:
                    onText(DELETE, null, 0, 1);
                    return true;
                case KeyEvent.KEYCODE_ENTER:
                    onText(COMMIT, "\n", 0, 0);
                    return true;
                case KeyEvent.KEYCODE_DPAD_UP:
                case KeyEvent.KEYCODE_DPAD_DOWN:
                case KeyEvent.KEYCODE_DPAD_LEFT:
                case KeyEvent.KEYCODE_DPAD_RIGHT:
                case KeyEvent.KEYCODE_MOVE_HOME:
                case KeyEvent.KEYCODE_MOVE_END:
                case KeyEvent.KEYCODE_PAGE_UP:
                case KeyEvent.KEYCODE_PAGE_DOWN:
                case KeyEvent.KEYCODE_TAB:
                case KeyEvent.KEYCODE_ESCAPE:
                    onText(KEY, null, event.getKeyCode(), event.getMetaState());
                    return true;
                default:
                    int typed = event.getUnicodeChar();
                    if (typed != 0) {
                        onText(COMMIT, new String(Character.toChars(typed)), 0, 0);
                    }
                    return true;
            }
        }
    }
}
