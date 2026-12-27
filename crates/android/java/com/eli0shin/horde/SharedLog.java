package com.eli0shin.horde;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;

import java.io.File;
import java.io.FileNotFoundException;

public final class SharedLog extends ContentProvider {
    static final String TYPE = "text/plain";

    static Uri uri(File log) {
        return new Uri.Builder()
            .scheme("content")
            .authority("com.eli0shin.horde.log")
            .appendPath(log.getName())
            .build();
    }

    private File file(Uri uri) {
        String name = uri.getLastPathSegment();
        File folder = new File(getContext().getFilesDir(), "horde/state/logs/share");
        return new File(folder, name == null ? "" : new File(name).getName());
    }

    @Override
    public boolean onCreate() {
        return true;
    }

    @Override
    public String getType(Uri uri) {
        return TYPE;
    }

    @Override
    public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        if (!mode.equals("r")) {
            throw new FileNotFoundException("The log can only be read");
        }
        return ParcelFileDescriptor.open(file(uri), ParcelFileDescriptor.MODE_READ_ONLY);
    }

    @Override
    public Cursor query(Uri uri, String[] columns, String selection, String[] values, String order) {
        String[] asked = columns != null
            ? columns
            : new String[] {OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE};
        File file = file(uri);
        Object[] row = new Object[asked.length];
        for (int i = 0; i < asked.length; i++) {
            row[i] = switch (asked[i]) {
                case OpenableColumns.DISPLAY_NAME -> file.getName();
                case OpenableColumns.SIZE -> file.length();
                default -> null;
            };
        }
        MatrixCursor found = new MatrixCursor(asked, 1);
        found.addRow(row);
        return found;
    }

    @Override
    public Uri insert(Uri uri, ContentValues values) {
        throw new UnsupportedOperationException();
    }

    @Override
    public int update(Uri uri, ContentValues values, String selection, String[] given) {
        throw new UnsupportedOperationException();
    }

    @Override
    public int delete(Uri uri, String selection, String[] given) {
        throw new UnsupportedOperationException();
    }
}
