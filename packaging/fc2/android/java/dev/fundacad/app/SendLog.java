package dev.fundacad.app;

import android.app.Activity;
import android.app.ActivityManager;
import android.app.ApplicationExitInfo;
import android.content.ClipData;
import android.content.Intent;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.util.Log;
import dev.fundacad.gpui.SharedFiles;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.Date;

/** Gathers what is known about the last runs in one text file and offers it to the other apps. */
public final class SendLog extends Activity {
    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        if (state != null) {
            finish();
            return;
        }
        new Thread(() -> {
            File log = new File(getFilesDir(), "fundacad-android-log.txt");
            try (OutputStream out = new FileOutputStream(log)) {
                write(out);
            } catch (IOException e) {
                Log.w("fundacad", "the log was not written", e);
            }
            runOnUiThread(() -> send(log));
        }).start();
    }

    private void send(File log) {
        Uri uri = SharedFiles.uri(this, log);
        Intent send = new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_STREAM, uri)
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        send.setClipData(ClipData.newRawUri(log.getName(), uri));
        startActivity(Intent.createChooser(send, getString(getResources()
                .getIdentifier("log_send", "string", getPackageName()))));
        finish();
    }

    private void write(OutputStream out) throws IOException {
        head(out, "device");
        text(out, new Date() + "\n" + Build.MANUFACTURER + " " + Build.MODEL + ", Android " + Build.VERSION.RELEASE
                + " (API " + Build.VERSION.SDK_INT + "), " + Build.BOARD + " " + Build.HARDWARE + ", "
                + Arrays.toString(Build.SUPPORTED_ABIS) + "\n" + getResources().getConfiguration() + "\n"
                + getResources().getDisplayMetrics() + "\n");
        exits(out);
        File[] logs = new File(getFilesDir(), "logs").listFiles();
        if (logs != null) {
            Arrays.sort(logs);
            for (File log : logs) {
                head(out, log.getName());
                try (InputStream in = new FileInputStream(log)) {
                    copy(in, out);
                }
            }
        }
        head(out, "logcat");
        Process logcat = new ProcessBuilder("logcat", "-d", "-v", "threadtime").redirectErrorStream(true).start();
        try (InputStream in = logcat.getInputStream()) {
            copy(in, out);
        }
    }

    /** Why the app ended the last times. */
    private void exits(OutputStream out) throws IOException {
        if (Build.VERSION.SDK_INT < 30) {
            return;
        }
        head(out, "last exits");
        ActivityManager manager = getSystemService(ActivityManager.class);
        for (ApplicationExitInfo exit : manager.getHistoricalProcessExitReasons(null, 0, 8)) {
            text(out, new Date(exit.getTimestamp()) + " " + exit + "\n");
            // Only an app that stopped answering leaves its trace as text.
            if (exit.getReason() == ApplicationExitInfo.REASON_ANR) {
                try (InputStream trace = exit.getTraceInputStream()) {
                    if (trace != null) {
                        copy(trace, out);
                    }
                }
            }
        }
    }

    private static void head(OutputStream out, String title) throws IOException {
        text(out, "\n==== " + title + " ====\n");
    }

    private static void text(OutputStream out, String text) throws IOException {
        out.write(text.getBytes(StandardCharsets.UTF_8));
    }

    private static void copy(InputStream in, OutputStream out) throws IOException {
        byte[] buffer = new byte[1 << 16];
        for (int n = in.read(buffer); n > 0; n = in.read(buffer)) {
            out.write(buffer, 0, n);
        }
    }
}
