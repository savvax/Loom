package org.telegram.loom.lab;

import android.os.Build;
import android.os.Bundle;
import android.os.PowerManager;
import android.view.WindowManager;
import java.io.File;
import java.nio.file.Files;
import java.nio.charset.StandardCharsets;
import org.telegram.loom.android.LoomHostActivity;

public final class LabActivity extends LoomHostActivity {
    @Override
    protected void onCreate(Bundle state) {
        String scenes = getIntent().getStringExtra("scene");
        if (scenes == null) scenes = "list";
        try {
            Files.deleteIfExists(new File(getFilesDir(), "result.json").toPath());
            Files.write(new File(getFilesDir(), "scene").toPath(), scenes.getBytes(StandardCharsets.UTF_8));
        } catch (java.io.IOException e) {
            throw new IllegalStateException(e);
        }
        super.onCreate(state);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
    }

    public String labEnvironment() {
        float rate = getWindowManager().getDefaultDisplay().getRefreshRate();
        float thermal = Float.NaN;
        if (Build.VERSION.SDK_INT >= 30) {
            thermal = getSystemService(PowerManager.class).getThermalHeadroom(0);
        }
        return rate + " " + thermal;
    }
}
