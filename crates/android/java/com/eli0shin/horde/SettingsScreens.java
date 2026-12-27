package com.eli0shin.horde;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ClipData;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.provider.OpenableColumns;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.File;
import java.io.FileNotFoundException;
import java.io.IOException;
import java.io.InputStream;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.util.ArrayList;
import java.util.List;

final class SettingsScreens {
    static {
        System.loadLibrary("horde_android");
    }

    private static final int PICK_FONTS = 1;
    private static final String[] FONT_TYPES = {
        "font/*",
        "application/font-sfnt",
        "application/vnd.ms-opentype",
        "application/x-font-opentype",
        "application/x-font-otf",
        "application/x-font-truetype",
        "application/x-font-ttf",
        "application/octet-stream",
    };

    private final Activity activity;
    private final List<SettingsScreen> open = new ArrayList<>();

    SettingsScreens(Activity activity) {
        this.activity = activity;
    }

    void open(String pages) {
        if (!open.isEmpty()) {
            return;
        }
        try {
            JSONArray list = new JSONArray(pages);
            for (int i = 0; i < list.length(); i++) {
                push(list.getJSONObject(i));
            }
        } catch (JSONException e) {
            throw new IllegalStateException(e);
        }
    }

    void push(JSONObject page) {
        SettingsScreen screen = new SettingsScreen(activity, this, page.toString());
        open.add(screen);
        screen.show();
    }

    void closed(SettingsScreen screen) {
        open.remove(screen);
    }

    boolean onTop(SettingsScreen screen) {
        return !open.isEmpty() && open.get(open.size() - 1) == screen;
    }

    void refresh() {
        for (SettingsScreen screen : new ArrayList<>(open)) {
            screen.refresh();
        }
    }

    void close() {
        for (SettingsScreen screen : new ArrayList<>(open)) {
            screen.dismiss();
        }
    }

    void share(File log) {
        Uri uri = SharedLog.uri(log);
        Intent send = new Intent(Intent.ACTION_SEND)
            .setType(SharedLog.TYPE)
            .putExtra(Intent.EXTRA_STREAM, uri)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        send.setClipData(ClipData.newRawUri(log.getName(), uri));
        activity.startActivity(Intent.createChooser(send, null));
    }

    void pickFonts() {
        Intent pick = new Intent(Intent.ACTION_OPEN_DOCUMENT)
            .addCategory(Intent.CATEGORY_OPENABLE)
            .setType("*/*")
            .putExtra(Intent.EXTRA_MIME_TYPES, FONT_TYPES)
            .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true);
        activity.startActivityForResult(pick, PICK_FONTS);
    }

    void result(int request, int result, Intent data) {
        if (request != PICK_FONTS || result != Activity.RESULT_OK || data == null) {
            return;
        }
        List<Uri> picked = new ArrayList<>();
        ClipData several = data.getClipData();
        if (several != null) {
            for (int i = 0; i < several.getItemCount(); i++) {
                picked.add(several.getItemAt(i).getUri());
            }
        } else if (data.getData() != null) {
            picked.add(data.getData());
        }
        new Thread(() -> addFonts(picked), "fonts").start();
    }

    private void addFonts(List<Uri> picked) {
        List<File> copies = new ArrayList<>();
        String unread = null;
        File folder = null;
        try {
            folder = Files.createTempDirectory(activity.getCacheDir().toPath(), "fonts").toFile();
            for (Uri uri : picked) {
                copies.add(copy(uri, folder));
            }
        } catch (IOException | RuntimeException e) {
            unread = "Android couldn't read the picked files: " + e.getMessage();
        }
        String why = unread;
        File copied = folder;
        activity.runOnUiThread(() -> {
            JSONArray paths = new JSONArray();
            for (File copy : copies) {
                paths.put(copy.getPath());
            }
            boolean added = nativeImportFonts(paths.toString());
            for (File copy : copies) {
                copy.delete();
            }
            if (copied != null) {
                copied.delete();
            }
            refresh();
            if (why != null || !added) {
                alert("Can't add the font", why != null ? why : "None of the picked files is a font.");
            }
        });
    }

    private File copy(Uri uri, File folder) throws IOException {
        File to = new File(folder, new File(name(uri)).getName());
        try (InputStream in = activity.getContentResolver().openInputStream(uri)) {
            if (in == null) {
                throw new FileNotFoundException(to.getName());
            }
            Files.copy(in, to.toPath(), StandardCopyOption.REPLACE_EXISTING);
        }
        return to;
    }

    private String name(Uri uri) {
        String[] columns = {OpenableColumns.DISPLAY_NAME};
        try (Cursor found = activity.getContentResolver().query(uri, columns, null, null, null)) {
            if (found != null && found.moveToFirst() && !found.isNull(0)) {
                return found.getString(0);
            }
        }
        return String.valueOf(uri.getLastPathSegment());
    }

    void alert(String title, String message) {
        if (activity.isFinishing() || activity.isDestroyed()) {
            return;
        }
        new AlertDialog.Builder(activity)
            .setTitle(title)
            .setMessage(message)
            .setPositiveButton(android.R.string.ok, null)
            .show();
    }

    static native String nativeScreen(String page);
    static native String nativeAct(String act);
    static native String nativeSave(String page, String fields);
    static native void nativeFontSize(double size);
    private static native boolean nativeImportFonts(String paths);
}
