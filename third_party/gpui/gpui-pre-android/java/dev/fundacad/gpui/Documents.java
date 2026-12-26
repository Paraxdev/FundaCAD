package dev.fundacad.gpui;

import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ContentResolver;
import android.content.Intent;
import android.content.SharedPreferences;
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

/**
 * The system's file picker for an app that works with paths. A picked document is copied into a folder of its own in
 * the app, and what the app later writes there is copied back to the document.
 */
final class Documents {
    private final GpuiActivity activity;
    private final File root;
    /** Folder name to document, kept so a file from the recent list still writes back after a restart. */
    private final SharedPreferences links;
    private final Map<String, FileObserver> watched = new HashMap<>();
    private final ExecutorService copies = Executors.newSingleThreadExecutor();

    Documents(GpuiActivity activity) {
        this.activity = activity;
        root = new File(activity.getFilesDir(), "documents");
        links = activity.getSharedPreferences("documents", 0);
        for (String folder : links.getAll().keySet()) {
            watch(folder);
        }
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
                try {
                    paths.add(take(uri, flags).getPath());
                } catch (IOException | RuntimeException e) {
                    Log.w(GpuiActivity.TAG, "could not read the picked file", e);
                }
            }
            GpuiActivity.onFiles(request, paths.isEmpty() ? null : String.join("\n", paths));
        });
    }

    private File take(Uri uri, int flags) throws IOException {
        ContentResolver resolver = activity.getContentResolver();
        try {
            resolver.takePersistableUriPermission(uri, flags);
        } catch (SecurityException e) {
            Log.w(GpuiActivity.TAG, "this file can be written back only until the app closes");
        }
        String folder = UUID.nameUUIDFromBytes(uri.toString().getBytes(StandardCharsets.UTF_8)).toString();
        File dir = new File(root, folder);
        if (!dir.isDirectory() && !dir.mkdirs()) {
            throw new IOException("no folder for the file");
        }
        File file = new File(dir, name(uri));
        FileObserver old = watched.remove(folder);
        if (old != null) {
            old.stopWatching();
        }
        try (InputStream in = resolver.openInputStream(uri); OutputStream out = new FileOutputStream(file)) {
            copy(in, out);
        }
        links.edit().putString(folder, file.getName() + "\n" + uri).apply();
        watch(folder);
        return file;
    }

    private String name(Uri uri) {
        try (Cursor c = activity.getContentResolver().query(
                uri, new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (c != null && c.moveToFirst() && c.getString(0) != null) {
                String name = c.getString(0).replaceAll("[/\\\\\\p{Cntrl}]", "_");
                if (!name.isEmpty() && !name.equals(".") && !name.equals("..")) {
                    return name;
                }
            }
        }
        return "document";
    }

    private void watch(String folder) {
        File dir = new File(root, folder);
        if (!dir.isDirectory()) {
            return;
        }
        FileObserver observer = new FileObserver(dir, FileObserver.CLOSE_WRITE | FileObserver.MOVED_TO) {
            @Override
            public void onEvent(int event, String name) {
                if (name != null) {
                    copies.execute(() -> writeBack(folder, name));
                }
            }
        };
        observer.startWatching();
        watched.put(folder, observer);
    }

    private void writeBack(String folder, String name) {
        String[] link = links.getString(folder, "").split("\n", 2);
        File file = new File(new File(root, folder), name);
        if (link.length != 2 || !file.isFile()) {
            return;
        }
        // The app adds its extension when the picker's name came back without one.
        boolean own = name.equals(link[0]) || name.startsWith(link[0] + ".")
                && !name.substring(link[0].length()).contains(".tmp");
        if (!own) {
            return;
        }
        try (InputStream in = new FileInputStream(file);
                OutputStream out = activity.getContentResolver().openOutputStream(Uri.parse(link[1]), "wt")) {
            copy(in, out);
        } catch (IOException | RuntimeException e) {
            Log.e(GpuiActivity.TAG, "could not write " + name + " back to its place", e);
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
