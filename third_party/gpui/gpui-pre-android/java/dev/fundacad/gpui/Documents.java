package dev.fundacad.gpui;

import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ContentResolver;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.os.FileObserver;
import android.provider.OpenableColumns;
import android.util.Log;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** The system's file picker, and the way to the documents picked in it. Rust keeps the copies the app works on. */
final class Documents {
    private static final String LINKS = "documents";
    private final GpuiActivity activity;
    private final Map<String, FileObserver> watched = new HashMap<>();
    private final ExecutorService copies = Executors.newSingleThreadExecutor();

    Documents(GpuiActivity activity) {
        this.activity = activity;
    }

    /** What an app of an older version noted here: folder, file name and document, a line each. */
    String oldLinks() {
        StringBuilder all = new StringBuilder();
        for (Map.Entry<String, ?> link : activity.getSharedPreferences(LINKS, 0).getAll().entrySet()) {
            all.append(link.getKey()).append('\n').append(link.getValue()).append('\n');
        }
        return all.toString();
    }

    void forgetOldLinks() {
        activity.getSharedPreferences(LINKS, 0).edit().clear().apply();
    }

    void pick(int request, boolean many) {
        Intent open = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        open.addCategory(Intent.CATEGORY_OPENABLE);
        // The system knows no type for .funda or .step, so a filter by type would hide them.
        open.setType("*/*");
        open.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, many);
        ask(open, request);
    }

    void create(int request, String name) {
        Intent save = new Intent(Intent.ACTION_CREATE_DOCUMENT);
        save.addCategory(Intent.CATEGORY_OPENABLE);
        save.setType("application/octet-stream");
        save.putExtra(Intent.EXTRA_TITLE, name);
        ask(save, request);
    }

    private void ask(Intent intent, int request) {
        try {
            activity.startActivityForResult(intent, request);
        } catch (ActivityNotFoundException e) {
            Log.w(GpuiActivity.TAG, "no file picker on this device");
            GpuiActivity.onFiles(request, null);
        }
    }

    void answered(int request, Intent data) {
        if (data == null) {
            GpuiActivity.onFiles(request, null);
            return;
        }
        List<Uri> picked = new ArrayList<>();
        ClipData many = data.getClipData();
        if (many != null) {
            for (int i = 0; i < many.getItemCount(); i++) {
                picked.add(many.getItemAt(i).getUri());
            }
        } else if (data.getData() != null) {
            picked.add(data.getData());
        }
        int flags = data.getFlags() & (Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
        copies.execute(() -> {
            List<String> paths = new ArrayList<>();
            for (Uri uri : picked) {
                String path = take(uri, flags);
                if (path != null) {
                    paths.add(path);
                }
            }
            GpuiActivity.onFiles(request, paths.isEmpty() ? null : String.join("\n", paths));
        });
    }

    private String take(Uri uri, int flags) {
        try {
            activity.getContentResolver().takePersistableUriPermission(uri, flags);
        } catch (SecurityException e) {
            Log.w(GpuiActivity.TAG, "this file can be written back only until the app closes");
        }
        String folder = UUID.nameUUIDFromBytes(uri.toString().getBytes(StandardCharsets.UTF_8)).toString();
        return GpuiActivity.onPicked(folder, uri.toString());
    }

    /** The name of a document, null when its app does not say. */
    String name(Uri uri) {
        try (Cursor c = activity.getContentResolver().query(
                uri, new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (c != null && c.moveToFirst() && c.getString(0) != null) {
                String name = c.getString(0).replaceAll("[/\\\\\\p{Cntrl}]", "_");
                if (!name.isEmpty() && !name.equals(".") && !name.equals("..")) {
                    return name;
                }
            }
        } catch (RuntimeException e) {
            Log.w(GpuiActivity.TAG, "the picked file does not say its name", e);
        }
        return null;
    }

    synchronized void watch(File dir) {
        FileObserver old = watched.remove(dir.getPath());
        if (old != null) {
            old.stopWatching();
        }
        FileObserver observer = new FileObserver(dir, FileObserver.CLOSE_WRITE | FileObserver.MOVED_TO) {
            @Override
            public void onEvent(int event, String name) {
                if (name != null) {
                    copies.execute(() -> GpuiActivity.onWritten(new File(dir, name).getPath()));
                }
            }
        };
        observer.startWatching();
        watched.put(dir.getPath(), observer);
    }

    void release(Uri uri) {
        try {
            activity.getContentResolver().releasePersistableUriPermission(
                    uri, Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
        } catch (SecurityException e) {
            Log.w(GpuiActivity.TAG, "there was no lasting permission to give back");
        }
    }

    /** Copies a document to or from a file of the app. Returns what went wrong, null when nothing did. */
    String copy(Uri uri, File file, boolean back) {
        ContentResolver resolver = activity.getContentResolver();
        try (InputStream in = back ? new FileInputStream(file) : resolver.openInputStream(uri);
                OutputStream out = back ? resolver.openOutputStream(uri, "wt") : new FileOutputStream(file)) {
            copy(in, out);
            return null;
        } catch (IOException | RuntimeException e) {
            Log.w(GpuiActivity.TAG, "could not " + (back ? "write " : "read ") + "a picked file", e);
            String why = e.getMessage();
            return why == null || why.isEmpty() ? e.getClass().getSimpleName() : why;
        }
    }

    private static void copy(InputStream in, OutputStream out) throws IOException {
        if (in == null || out == null) {
            throw new IOException("the file cannot be opened");
        }
        byte[] part = new byte[1 << 16];
        for (int n; (n = in.read(part)) > 0; ) {
            out.write(part, 0, n);
        }
    }
}
