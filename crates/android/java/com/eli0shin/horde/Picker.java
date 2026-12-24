package com.eli0shin.horde;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ContentResolver;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.provider.MediaStore;
import android.view.Menu;

import java.util.ArrayList;
import java.util.List;

final class Picker {
    private static final int PICK_ATTACHMENTS = 2;
    private static final String TERMINAL = "picking-for";

    private final Activity activity;
    private String terminal;

    Picker(Activity activity, Bundle saved) {
        this.activity = activity;
        terminal = saved == null ? null : saved.getString(TERMINAL);
    }

    void save(Bundle state) {
        state.putString(TERMINAL, terminal);
    }

    void pickFor(String terminal) {
        this.terminal = terminal;
    }

    void fill(Menu menu) {
        Intent photos = new Intent(MediaStore.ACTION_PICK_IMAGES)
            .setType("image/*")
            .putExtra(MediaStore.EXTRA_PICK_IMAGES_MAX, MediaStore.getPickImagesMaxLimit())
            .putExtra(MediaStore.EXTRA_PICK_IMAGES_IN_ORDER, true);
        Intent files = new Intent(Intent.ACTION_OPEN_DOCUMENT)
            .addCategory(Intent.CATEGORY_OPENABLE)
            .setType("*/*")
            .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true);
        add(menu, "Photos", photos);
        add(menu, "Files", files);
    }

    private void add(Menu menu, String title, Intent picker) {
        menu.add(title).setOnMenuItemClickListener(item -> {
            try {
                activity.startActivityForResult(picker, PICK_ATTACHMENTS);
            } catch (ActivityNotFoundException e) {
                HordeView.failed("Couldn't open " + title, "This phone has no app to pick them with");
            }
            return true;
        });
    }

    void picked(int request, int result, Intent data) {
        if (request != PICK_ATTACHMENTS) {
            return;
        }
        String address = terminal;
        terminal = null;
        if (result == Activity.RESULT_OK && data != null && address != null) {
            HordeView.picked(address, uris(data));
        }
    }

    private static String[] uris(Intent data) {
        ClipData many = data.getClipData();
        if (many != null) {
            return uris(many);
        }
        Uri one = data.getData();
        return one == null ? new String[0] : new String[] {one.toString()};
    }

    static boolean isFile(Uri uri) {
        return ContentResolver.SCHEME_CONTENT.equals(uri.getScheme());
    }

    static String[] uris(ClipData clip) {
        List<String> uris = new ArrayList<>();
        for (int i = 0; i < clip.getItemCount(); i++) {
            Uri uri = clip.getItemAt(i).getUri();
            if (uri != null && isFile(uri)) {
                uris.add(uri.toString());
            }
        }
        return uris.toArray(new String[0]);
    }
}
