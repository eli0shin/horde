package com.eli0shin.horde;

import android.content.ContentResolver;
import android.database.Cursor;
import android.graphics.Bitmap;
import android.graphics.ImageDecoder;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;
import android.webkit.MimeTypeMap;

import java.io.ByteArrayOutputStream;
import java.io.FileNotFoundException;
import java.io.IOException;

final class Attachments {
    private static final long MOST_PIXELS = 50_000_000;

    private final ContentResolver resolver;

    Attachments(ContentResolver resolver) {
        this.resolver = resolver;
    }

    String name(String uri) {
        String[] columns = {OpenableColumns.DISPLAY_NAME};
        try (Cursor found = resolver.query(Uri.parse(uri), columns, null, null, null)) {
            return found != null && found.moveToFirst() ? found.getString(0) : null;
        }
    }

    String type(String uri) {
        return resolver.getType(Uri.parse(uri));
    }

    String extension(String type) {
        return MimeTypeMap.getSingleton().getExtensionFromMimeType(type);
    }

    int open(String uri) throws FileNotFoundException {
        ParcelFileDescriptor file = resolver.openFileDescriptor(Uri.parse(uri), "r");
        if (file == null) {
            throw new FileNotFoundException(uri);
        }
        return file.detachFd();
    }

    Bitmap decode(String uri) throws IOException {
        return ImageDecoder.decodeBitmap(
            ImageDecoder.createSource(resolver, Uri.parse(uri)),
            (decoder, info, source) -> {
                decoder.setAllocator(ImageDecoder.ALLOCATOR_SOFTWARE);
                long pixels = (long) info.getSize().getWidth() * info.getSize().getHeight();
                int sample = 1;
                while (pixels / ((long) sample * sample) > MOST_PIXELS) {
                    sample++;
                }
                decoder.setTargetSampleSize(sample);
            });
    }

    byte[] jpeg(Bitmap picture, int quality) {
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        return picture.compress(Bitmap.CompressFormat.JPEG, quality, out) ? out.toByteArray() : null;
    }

    Bitmap smaller(Bitmap picture, double scale) {
        int width = (int) Math.max(1, picture.getWidth() * scale);
        int height = (int) Math.max(1, picture.getHeight() * scale);
        return Bitmap.createScaledBitmap(picture, width, height, true);
    }
}
