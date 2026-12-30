package org.telegram.loom.lab;

import android.os.Build;
import android.os.Bundle;
import android.os.Debug;
import android.os.PowerManager;
import android.view.WindowManager;
import java.io.File;
import java.nio.file.Files;
import java.nio.charset.StandardCharsets;
import java.util.HashMap;
import org.json.JSONObject;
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

    public String labMemory() {
        Debug.MemoryInfo info = new Debug.MemoryInfo();
        Debug.getMemoryInfo(info);
        HashMap<String, Long> values = new HashMap<>();
        for (String name : new String[]{"graphics", "java-heap", "native-heap", "stack", "code",
                                        "private-other", "system", "total-pss", "total-swap"}) {
            String value = info.getMemoryStat("summary." + name);
            if (value != null) values.put(name.replace('-', '_') + "_kib", Long.parseLong(value));
        }
        values.put("native_allocated_bytes", Debug.getNativeHeapAllocatedSize());
        values.put("native_free_bytes", Debug.getNativeHeapFreeSize());
        values.put("native_heap_bytes", Debug.getNativeHeapSize());
        return new JSONObject(values).toString();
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
