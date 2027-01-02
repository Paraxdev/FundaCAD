package dev.fundacad.gpui;

import android.app.Activity;
import android.app.PendingIntent;
import android.content.ActivityNotFoundException;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.pm.PackageInstaller;
import android.content.pm.PackageManager;
import android.content.pm.Signature;
import android.net.ConnectivityManager;
import android.net.Uri;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.provider.Settings;
import android.util.Log;
import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.Arrays;
import java.util.HashSet;

/** Hands an APK of this same app to Android's installer, which asks the person before it installs. */
public final class Installer {
    private static final String TAG = "gpui";

    /** As `Answer` in installer.rs. */
    public static final int NOT_ALLOWED = 0, ALLOWED = 1, INSTALLED = 2, DECLINED = 3, OTHER_KEY = 4, NO_SPACE = 5,
            OLDER = 6, BLOCKED = 7, UNFIT = 8, FAILED = 9, NO_ANSWER = 10;

    /** How long Android gets to say something once its question is gone. Its installer answers in seconds. */
    private static final long PATIENCE = 90_000;

    public interface Listener {
        void answered(int request, int answer, String why);
    }

    private static Installer current;

    private final Activity activity;
    private final Listener listener;
    private final Handler ui = new Handler(Looper.getMainLooper());
    private final Runnable giveUp = () -> done(NO_ANSWER, null);
    private boolean front;
    private int settingsRequest = -1;
    private int request = -1;
    private int session = -1;
    /** Android's question, kept while the app is not in front, as only then it may be shown. */
    private Intent question;

    public Installer(Activity activity, Listener listener) {
        this.activity = activity;
        this.listener = listener;
        current = this;
    }

    public void resumed() {
        front = true;
        if (settingsRequest >= 0) {
            int asked = settingsRequest;
            settingsRequest = -1;
            listener.answered(asked, allowed() ? ALLOWED : NOT_ALLOWED, null);
        }
        if (question != null) {
            ask();
        } else if (request >= 0) {
            ui.postDelayed(giveUp, PATIENCE);
        }
    }

    public void paused() {
        front = false;
        ui.removeCallbacks(giveUp);
    }

    public boolean allowed() {
        return activity.getPackageManager().canRequestPackageInstalls();
    }

    /** Opens the setting that lets this app ask for installs, and answers when the person comes back. */
    public void askAllowed(int asked) {
        ui.post(() -> {
            settingsRequest = asked;
            try {
                activity.startActivity(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                        Uri.parse("package:" + activity.getPackageName())));
            } catch (ActivityNotFoundException | SecurityException e) {
                Log.w(TAG, "the install setting does not open", e);
                settingsRequest = -1;
                listener.answered(asked, NOT_ALLOWED, null);
            }
        });
    }

    public boolean metered() {
        ConnectivityManager network = activity.getSystemService(ConnectivityManager.class);
        return network != null && network.isActiveNetworkMetered();
    }

    /** The version code and the SHA-256 of the certificate of the app that runs. */
    public String own() {
        try {
            PackageInfo own = info(activity.getPackageManager(), null, true);
            Signature[] by = signers(own);
            StringBuilder hex = new StringBuilder();
            if (by.length == 1) {
                for (byte b : MessageDigest.getInstance("SHA-256").digest(by[0].toByteArray())) {
                    hex.append(String.format("%02x", b));
                }
            }
            return own.getLongVersionCode() + "\n" + hex;
        } catch (PackageManager.NameNotFoundException | NoSuchAlgorithmException e) {
            throw new IllegalStateException(e);
        }
    }

    /** The version code of the APK at `path`, whether it is this app with its key, and its version, null for no APK. */
    public String inspect(String path) {
        PackageManager packages = activity.getPackageManager();
        try {
            PackageInfo apk = info(packages, path, true);
            // Note: some Android versions leave the newer field empty for a file that is not installed.
            if (apk != null && signers(apk).length == 0) {
                apk = info(packages, path, false);
            }
            if (apk == null) {
                return null;
            }
            PackageInfo own = info(packages, null, true);
            HashSet<Signature> theirs = new HashSet<>(Arrays.asList(signers(apk)));
            HashSet<Signature> ours = new HashSet<>(Arrays.asList(signers(own)));
            boolean same = activity.getPackageName().equals(apk.packageName) && !ours.isEmpty() && ours.equals(theirs);
            return apk.getLongVersionCode() + "\n" + same + "\n" + apk.versionName;
        } catch (PackageManager.NameNotFoundException e) {
            throw new IllegalStateException(e);
        }
    }

    @SuppressWarnings("deprecation")
    private PackageInfo info(PackageManager packages, String path, boolean newer)
            throws PackageManager.NameNotFoundException {
        int flags = newer ? PackageManager.GET_SIGNING_CERTIFICATES : PackageManager.GET_SIGNATURES;
        return path == null
                ? packages.getPackageInfo(activity.getPackageName(), flags)
                : packages.getPackageArchiveInfo(path, flags);
    }

    @SuppressWarnings("deprecation")
    private static Signature[] signers(PackageInfo of) {
        Signature[] by = of.signingInfo != null ? of.signingInfo.getApkContentsSigners() : of.signatures;
        return by != null ? by : new Signature[0];
    }

    /** Copies the APK to Android's installer and lets it ask. Blocks for the copy, so it is called off the UI thread. */
    public void install(int asked, String path) {
        PackageInstaller installer = activity.getPackageManager().getPackageInstaller();
        int id = -1;
        try {
            for (PackageInstaller.SessionInfo old : installer.getMySessions()) {
                try {
                    installer.abandonSession(old.getSessionId());
                } catch (SecurityException e) {
                    Log.w(TAG, "an old install stays", e);
                }
            }
            File apk = new File(path);
            PackageInstaller.SessionParams wanted =
                    new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
            wanted.setAppPackageName(activity.getPackageName());
            wanted.setSize(apk.length());
            wanted.setInstallReason(PackageManager.INSTALL_REASON_USER);
            if (Build.VERSION.SDK_INT >= 31) {
                wanted.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_REQUIRED);
            }
            id = installer.createSession(wanted);
            try (PackageInstaller.Session open = installer.openSession(id)) {
                try (InputStream from = new FileInputStream(apk); OutputStream to = open.openWrite("app", 0, apk.length())) {
                    byte[] some = new byte[1 << 16];
                    for (int n = from.read(some); n >= 0; n = from.read(some)) {
                        to.write(some, 0, n);
                    }
                    open.fsync(to);
                }
                int made = id;
                ui.post(() -> {
                    request = asked;
                    session = made;
                    question = null;
                    if (front) {
                        ui.postDelayed(giveUp, PATIENCE);
                    }
                });
                // Note: Android fills in the intent, which it cannot do when it is immutable.
                int flags = PendingIntent.FLAG_UPDATE_CURRENT
                        | (Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0);
                Intent status = new Intent(activity, Status.class);
                open.commit(PendingIntent.getBroadcast(activity, id, status, flags).getIntentSender());
            }
        } catch (IOException | RuntimeException e) {
            Log.w(TAG, "the update was not handed over", e);
            if (id >= 0) {
                try {
                    installer.abandonSession(id);
                } catch (RuntimeException gone) {
                    Log.w(TAG, "the failed install stays", gone);
                }
            }
            String why = String.valueOf(e.getMessage());
            int answer = reason(PackageInstaller.STATUS_FAILURE, why + (why.contains("space") ? " INSUFFICIENT_STORAGE" : ""));
            ui.post(() -> {
                ui.removeCallbacks(giveUp);
                request = -1;
                session = -1;
                listener.answered(asked, answer, why);
            });
        }
    }

    private void ask() {
        Intent asks = question;
        question = null;
        try {
            activity.startActivity(asks);
        } catch (ActivityNotFoundException | SecurityException e) {
            done(FAILED, e.getMessage());
        }
    }

    private void done(int answer, String why) {
        ui.removeCallbacks(giveUp);
        int asked = request;
        request = -1;
        session = -1;
        question = null;
        if (asked >= 0) {
            listener.answered(asked, answer, why);
        }
    }

    static int reason(int status, String why) {
        String said = why == null ? "" : why;
        if (said.contains("VERSION_DOWNGRADE")) {
            return OLDER;
        }
        if (said.contains("INSUFFICIENT_STORAGE")) {
            return NO_SPACE;
        }
        if (said.contains("UPDATE_INCOMPATIBLE")) {
            return OTHER_KEY;
        }
        // Play Protect's refusal arrives as an aborted install.
        if (said.contains("VERIFICATION_FAILURE") || said.contains("USER_RESTRICTED")) {
            return BLOCKED;
        }
        switch (status) {
            case PackageInstaller.STATUS_SUCCESS:
                return INSTALLED;
            case PackageInstaller.STATUS_FAILURE_ABORTED:
                return DECLINED;
            case PackageInstaller.STATUS_FAILURE_BLOCKED:
                return BLOCKED;
            case PackageInstaller.STATUS_FAILURE_CONFLICT:
                return OTHER_KEY;
            case PackageInstaller.STATUS_FAILURE_STORAGE:
                return NO_SPACE;
            case PackageInstaller.STATUS_FAILURE_INCOMPATIBLE:
                return UNFIT;
            default:
                return FAILED;
        }
    }

    /** What Android says about the install. It is not exported, so only Android and this app reach it. */
    public static final class Status extends BroadcastReceiver {
        @Override
        @SuppressWarnings("deprecation")
        public void onReceive(Context context, Intent said) {
            Installer here = current;
            int id = said.getIntExtra(PackageInstaller.EXTRA_SESSION_ID, -1);
            // The newer version may be started for this alone, and an install given up on may still answer.
            if (here == null || here.request < 0 || id != here.session) {
                return;
            }
            int status = said.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE);
            if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
                here.ui.removeCallbacks(here.giveUp);
                here.question = said.getParcelableExtra(Intent.EXTRA_INTENT);
                if (here.question == null) {
                    here.done(FAILED, null);
                } else if (here.front) {
                    here.ask();
                }
                return;
            }
            String why = said.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE);
            here.done(reason(status, why), why);
        }
    }
}
