package io.github.juanluci.starling;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.hardware.display.DisplayManager;
import android.hardware.display.VirtualDisplay;
import android.media.MediaRecorder;
import android.media.projection.MediaProjection;
import android.media.projection.MediaProjectionManager;
import android.net.Uri;
import android.os.Build;
import android.os.Environment;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.provider.MediaStore;
import android.util.Log;
import android.view.Surface;
import java.io.File;
import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.Locale;

/**
 * Records the device's screen (and the microphone when the player asked for it) through Android's
 * MediaProjection and MediaRecorder, saving an H.264/AAC MP4 in Movies/Zenex. The game starts it
 * after asking for the screen capture permission (StarlingActivity.startScreenRecording) and can
 * stop it from the Diagnostics page or the notification's Stop button. The service runs as a
 * mediaProjection foreground service in the game's process, so the recording status is read
 * directly by the game (StarlingActivity.screenRecordingStatus).
 */
public final class ScreenRecordService extends Service {
    private static final String TAG = "starling";
    private static final String CHANNEL = "screen_record";
    private static final int NOTIFICATION = 2;
    private static final String ACTION_START = "io.github.juanluci.starling.SCREEN_RECORD_START";
    private static final String ACTION_STOP = "io.github.juanluci.starling.SCREEN_RECORD_STOP";
    private static final String EXTRA_RESULT_CODE = "result_code";
    private static final String EXTRA_RESULT_DATA = "result_data";
    private static final String EXTRA_AUDIO = "audio";
    private static final String EXTRA_WIDTH = "width";
    private static final String EXTRA_HEIGHT = "height";
    private static final String EXTRA_DENSITY = "density";
    private static final String FOLDER = "Zenex";

    private static volatile String state = "idle";
    private static volatile boolean withAudio;
    private static volatile String outputPath = "";
    private static volatile String outputUri = "";
    private static volatile String lastSavedPath = "";
    private static volatile String lastError = "";
    private static volatile long startedAt;
    private static volatile long savedAt;
    private static volatile int videoWidth;
    private static volatile int videoHeight;
    private static volatile ScreenRecordService instance;

    private MediaProjection projection;
    private MediaProjection.Callback projectionCallback;
    private VirtualDisplay virtualDisplay;
    private MediaRecorder recorder;
    private android.os.ParcelFileDescriptor outputFd;
    private Uri mediaStoreUri;
    private File outputFile;
    private String outputName = "";
    private boolean stopping;
    private boolean recorderStarted;
    private final Handler main = new Handler(Looper.getMainLooper());

    /** Called on the UI thread before Android's screen capture dialog is shown. */
    static void beginRequest(boolean audio) {
        state = "requesting";
        withAudio = audio;
        lastError = "";
        outputPath = "";
        outputUri = "";
        startedAt = 0;
    }

    /** Whether a recording is being set up or running. */
    static boolean isActive() {
        String s = state;
        return "starting".equals(s) || "recording".equals(s) || "stopping".equals(s);
    }

    /** Whether the screen capture permission dialog is being answered. */
    static boolean isBusy() {
        return "requesting".equals(state) || isActive();
    }

    /** The player refused Android's screen capture dialog. */
    static void reportDenied() {
        state = "error";
        lastError = "Screen capture permission was denied";
        Log.i(TAG, "Screen recording: permission denied");
    }

    /** A failure before the service could start (no capture service, refusal to start). */
    static void reportError(String message) {
        state = "error";
        lastError = message == null || message.isEmpty() ? "Screen recording failed" : message;
        Log.w(TAG, "Screen recording failed: " + lastError);
    }

    /** Start recording after Android returned its screen capture permission. */
    static void start(Context context, int resultCode, Intent resultData, boolean audio,
            int width, int height, int density) {
        withAudio = audio;
        state = "starting";
        lastError = "";
        outputPath = "";
        outputUri = "";
        startedAt = 0;
        Intent intent = new Intent(context, ScreenRecordService.class)
                .setAction(ACTION_START)
                .putExtra(EXTRA_RESULT_CODE, resultCode)
                .putExtra(EXTRA_RESULT_DATA, resultData)
                .putExtra(EXTRA_AUDIO, audio)
                .putExtra(EXTRA_WIDTH, width)
                .putExtra(EXTRA_HEIGHT, height)
                .putExtra(EXTRA_DENSITY, density);
        try {
            context.startForegroundService(intent);
        } catch (RuntimeException e) {
            reportError("Could not start the recording service: " + e.getMessage());
        }
    }

    /** Ask the running service to stop and save what it has, from the game's UI. */
    static void requestStop(Context context) {
        final ScreenRecordService service = instance;
        if (service != null) {
            service.main.post(new Runnable() {
                @Override
                public void run() {
                    service.stopInternal("user");
                }
            });
            return;
        }
        // Still starting the service: its notification is not up yet. Cancel the request.
        if ("starting".equals(state) || "requesting".equals(state)) {
            state = "idle";
            lastError = "";
        }
    }

    /**
     * Finalize any recording before the game's process ends (StarlingActivity.onDestroy ends the
     * whole process, which would leave the MP4 without its index).
     */
    static void stopBeforeExit() {
        ScreenRecordService service = instance;
        if (service != null) {
            service.stopInternal("activity_destroyed");
        } else if ("requesting".equals(state)) {
            state = "idle";
        }
    }

    /** The recording state as the game reads it (JSON; the same values the panel shows). */
    static String statusJson() {
        String s = state;
        long elapsed = "recording".equals(s) && startedAt > 0
                ? Math.max(0L, System.currentTimeMillis() - startedAt) : 0L;
        StringBuilder json = new StringBuilder(256);
        json.append('{')
                .append("\"state\":\"").append(jsonEscape(s)).append("\",")
                .append("\"active\":").append(isActive()).append(',')
                .append("\"withAudio\":").append(withAudio).append(',')
                .append("\"path\":\"").append(jsonEscape(outputPath)).append("\",")
                .append("\"uri\":\"").append(jsonEscape(outputUri)).append("\",")
                .append("\"savedPath\":\"").append(jsonEscape(lastSavedPath)).append("\",")
                .append("\"error\":\"").append(jsonEscape(lastError)).append("\",")
                .append("\"elapsedMs\":").append(elapsed).append(',')
                .append("\"width\":").append(videoWidth).append(',')
                .append("\"height\":").append(videoHeight)
                .append('}');
        return json.toString();
    }

    private static String jsonEscape(String text) {
        if (text == null) {
            return "";
        }
        StringBuilder out = new StringBuilder(text.length() + 8);
        for (int i = 0; i < text.length(); i++) {
            char c = text.charAt(i);
            switch (c) {
                case '\\': out.append("\\\\"); break;
                case '"': out.append("\\\""); break;
                case '\n': out.append("\\n"); break;
                case '\r': out.append("\\r"); break;
                case '\t': out.append("\\t"); break;
                default:
                    if (c < 0x20) {
                        out.append(String.format(Locale.US, "\\u%04x", (int) c));
                    } else {
                        out.append(c);
                    }
            }
        }
        return out.toString();
    }

    @Override
    public void onCreate() {
        super.onCreate();
        instance = this;
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        if (intent == null) {
            return START_NOT_STICKY;
        }
        if (ACTION_STOP.equals(intent.getAction())) {
            stopInternal("notification");
            return START_NOT_STICKY;
        }
        if (!ACTION_START.equals(intent.getAction())) {
            return START_NOT_STICKY;
        }
        if (recorderStarted || projection != null) {
            // Already recording: keep the running session.
            return START_NOT_STICKY;
        }
        startRecording(intent);
        return START_NOT_STICKY;
    }

    @SuppressWarnings("deprecation")
    private void startRecording(Intent intent) {
        state = "starting";
        lastError = "";
        boolean audio = intent.getBooleanExtra(EXTRA_AUDIO, false);
        withAudio = audio;
        int width = intent.getIntExtra(EXTRA_WIDTH, 1280);
        int height = intent.getIntExtra(EXTRA_HEIGHT, 720);
        int density = intent.getIntExtra(EXTRA_DENSITY, 320);
        // startForegroundService gives the service a few seconds to call startForeground(): do it
        // before validating the rest, so even a bad request leaves the foreground state clean.
        Notification notification = buildNotification(audio);
        try {
            if (Build.VERSION.SDK_INT >= 30) {
                int type = ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION;
                if (audio) {
                    type |= ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE;
                }
                startForeground(NOTIFICATION, notification, type);
            } else if (Build.VERSION.SDK_INT >= 29) {
                startForeground(NOTIFICATION, notification,
                        ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION);
            } else {
                startForeground(NOTIFICATION, notification);
            }
        } catch (RuntimeException e) {
            fail("Android refused the foreground recording service: " + e.getMessage());
            return;
        }
        int resultCode = intent.getIntExtra(EXTRA_RESULT_CODE, 0);
        Intent resultData = (Intent) intent.getParcelableExtra(EXTRA_RESULT_DATA);
        if (resultCode == 0 || resultData == null) {
            fail("Screen capture permission result was missing");
            return;
        }
        if (width < 2 || height < 2) {
            width = 1280;
            height = 720;
        }
        double scale = Math.min(1.0, 1920.0 / Math.max(width, height));
        width = Math.max(2, ((int) Math.round(width * scale)) & ~1);
        height = Math.max(2, ((int) Math.round(height * scale)) & ~1);
        if (density <= 0) {
            density = 320;
        }
        // The projection is created only after the mediaProjection foreground service is up
        // (Android 14 and up require this order), and its callback is registered before the
        // virtual display exists (Android 14 and up require this too).
        try {
            MediaProjectionManager manager =
                    (MediaProjectionManager) getSystemService(Context.MEDIA_PROJECTION_SERVICE);
            if (manager == null) {
                fail("Screen capture is not available on this device");
                return;
            }
            projection = manager.getMediaProjection(resultCode, resultData);
            if (projection == null) {
                fail("Android did not provide a screen capture session");
                return;
            }
            projectionCallback = new MediaProjection.Callback() {
                @Override
                public void onStop() {
                    if (!stopping) {
                        Log.i(TAG, "Screen recording: projection stopped by system");
                        stopInternal("projection_stopped");
                    }
                }
            };
            projection.registerCallback(projectionCallback, main);

            prepareOutput();
            recorder = newRecorder();
            recorder.setOnErrorListener(new MediaRecorder.OnErrorListener() {
                @Override
                public void onError(MediaRecorder mr, int what, int extra) {
                    Log.w(TAG, "MediaRecorder error " + what + "/" + extra);
                    if (!stopping) {
                        lastError = "Recorder error (" + what + "/" + extra + ")";
                        stopInternal("recorder_error");
                    }
                }
            });
            if (audio) {
                recorder.setAudioSource(MediaRecorder.AudioSource.MIC);
            }
            recorder.setVideoSource(MediaRecorder.VideoSource.SURFACE);
            recorder.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4);
            recorder.setVideoEncoder(MediaRecorder.VideoEncoder.H264);
            recorder.setVideoSize(width, height);
            recorder.setVideoFrameRate(30);
            int bitrate = Math.max(2_000_000, Math.min(12_000_000, width * height * 4));
            recorder.setVideoEncodingBitRate(bitrate);
            if (audio) {
                recorder.setAudioEncoder(MediaRecorder.AudioEncoder.AAC);
                recorder.setAudioSamplingRate(44100);
                recorder.setAudioChannels(1);
                recorder.setAudioEncodingBitRate(128000);
            }
            if (outputFd != null) {
                recorder.setOutputFile(outputFd.getFileDescriptor());
            } else {
                recorder.setOutputFile(outputFile.getAbsolutePath());
            }
            recorder.prepare();
            Surface surface = recorder.getSurface();
            virtualDisplay = projection.createVirtualDisplay("Zenex", width, height, density,
                    DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR, surface, null, main);
            if (virtualDisplay == null) {
                throw new java.io.IOException("Could not create the screen capture display");
            }
            recorder.start();
            recorderStarted = true;
            videoWidth = width;
            videoHeight = height;
            startedAt = System.currentTimeMillis();
            state = "recording";
            Log.i(TAG, "Screen recording started: " + outputPath + " (" + width + "x" + height
                    + ", audio=" + audio + ")");
        } catch (Exception e) {
            fail("Could not start screen recording: " + e.getMessage());
        }
    }

    @SuppressWarnings("deprecation")
    private MediaRecorder newRecorder() {
        if (Build.VERSION.SDK_INT >= 31) {
            return new MediaRecorder(this);
        }
        return new MediaRecorder();
    }

    /** Pick the destination: Movies/Zenex through MediaStore on Android 10+, a file before. */
    private void prepareOutput() throws Exception {
        String stamp = new SimpleDateFormat("yyyyMMdd-HHmmss", Locale.US).format(new Date());
        outputName = "zenex-" + stamp + ".mp4";
        if (Build.VERSION.SDK_INT >= 29) {
            ContentResolver resolver = getContentResolver();
            ContentValues values = new ContentValues();
            values.put(MediaStore.Video.Media.DISPLAY_NAME, outputName);
            values.put(MediaStore.Video.Media.MIME_TYPE, "video/mp4");
            values.put(MediaStore.Video.Media.RELATIVE_PATH,
                    Environment.DIRECTORY_MOVIES + "/" + FOLDER);
            values.put(MediaStore.Video.Media.IS_PENDING, 1);
            mediaStoreUri = resolver.insert(
                    MediaStore.Video.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY),
                    values);
            if (mediaStoreUri == null) {
                throw new java.io.IOException("Could not create the video in Movies/" + FOLDER);
            }
            outputFd = resolver.openFileDescriptor(mediaStoreUri, "w");
            if (outputFd == null) {
                throw new java.io.IOException("Could not open the video file for writing");
            }
            outputPath = Environment.DIRECTORY_MOVIES + "/" + FOLDER + "/" + outputName;
            outputUri = mediaStoreUri.toString();
        } else {
            File dir;
            if (checkSelfPermission(android.Manifest.permission.WRITE_EXTERNAL_STORAGE)
                    == android.content.pm.PackageManager.PERMISSION_GRANTED) {
                dir = new File(Environment.getExternalStoragePublicDirectory(
                        Environment.DIRECTORY_MOVIES), FOLDER);
            } else {
                File external = getExternalFilesDir(Environment.DIRECTORY_MOVIES);
                dir = new File(external != null ? external : getFilesDir(), FOLDER);
            }
            if (!dir.isDirectory() && !dir.mkdirs()) {
                throw new java.io.IOException("Could not create " + dir.getAbsolutePath());
            }
            outputFile = new File(dir, outputName);
            outputPath = outputFile.getAbsolutePath();
            outputUri = "";
        }
    }

    /** Stop the recorder, finalize the MP4 and clean everything up. Runs on the main thread. */
    private void stopInternal(String reason) {
        if (stopping) {
            return;
        }
        stopping = true;
        boolean wasRecording = recorderStarted;
        if (wasRecording) {
            state = "stopping";
        }
        boolean saved = false;
        String failure = null;
        if (recorder != null) {
            if (recorderStarted) {
                try {
                    recorder.stop();
                    saved = true;
                } catch (RuntimeException e) {
                    failure = "Recorder stop failed: " + e.getMessage();
                    Log.w(TAG, "Screen recording stop failed", e);
                }
            }
            try {
                recorder.reset();
            } catch (RuntimeException ignored) {
                // Already in an error state.
            }
            try {
                recorder.release();
            } catch (RuntimeException ignored) {
                // Nothing left to release.
            }
            recorder = null;
        }
        recorderStarted = false;
        if (outputFd != null) {
            try {
                outputFd.close();
            } catch (Exception ignored) {
                // The file is handled below.
            }
            outputFd = null;
        }
        if (mediaStoreUri != null) {
            Uri uri = mediaStoreUri;
            mediaStoreUri = null;
            ContentResolver resolver = getContentResolver();
            if (saved) {
                ContentValues values = new ContentValues();
                values.put(MediaStore.Video.Media.IS_PENDING, 0);
                try {
                    resolver.update(uri, values, null, null);
                } catch (RuntimeException e) {
                    failure = "Could not publish the video: " + e.getMessage();
                    Log.w(TAG, "Screen recording publish failed", e);
                }
            } else {
                try {
                    resolver.delete(uri, null, null);
                } catch (RuntimeException ignored) {
                    // Best effort.
                }
                outputPath = "";
                outputUri = "";
            }
        } else if (outputFile != null && !saved) {
            if (outputFile.exists() && !outputFile.delete()) {
                Log.w(TAG, "Could not delete incomplete recording " + outputPath);
            }
            outputPath = "";
        }
        outputFile = null;
        if (virtualDisplay != null) {
            try {
                virtualDisplay.release();
            } catch (RuntimeException ignored) {
                // Already released.
            }
            virtualDisplay = null;
        }
        if (projection != null) {
            try {
                if (projectionCallback != null) {
                    projection.unregisterCallback(projectionCallback);
                }
            } catch (RuntimeException ignored) {
                // Already gone.
            }
            try {
                projection.stop();
            } catch (RuntimeException ignored) {
                // Already stopped by the system.
            }
            projection = null;
            projectionCallback = null;
        }
        if (saved) {
            lastSavedPath = outputPath;
            savedAt = System.currentTimeMillis();
            lastError = "";
            state = "idle";
            Log.i(TAG, "Screen recording saved: " + outputPath + " (" + reason + ")");
        } else if (failure != null || wasRecording || "recorder_error".equals(reason)
                || "start_failed".equals(reason)) {
            state = "error";
            if (failure != null) {
                lastError = failure;
            } else if (lastError == null || lastError.isEmpty()) {
                lastError = "Screen recording failed";
            }
            outputPath = "";
            outputUri = "";
        } else {
            state = "idle";
            outputPath = "";
            outputUri = "";
        }
        stopping = false;
        try {
            stopForeground(STOP_FOREGROUND_REMOVE);
        } catch (RuntimeException ignored) {
            // Not in the foreground.
        }
        stopSelf();
    }

    private void fail(String message) {
        lastError = message == null || message.isEmpty() ? "Screen recording failed" : message;
        Log.w(TAG, "Screen recording failed: " + lastError);
        stopInternal("start_failed");
        // A failed start is always reported as an error, even if cleanup saved something odd.
        state = "error";
        lastError = message == null || message.isEmpty() ? "Screen recording failed" : message;
        outputPath = "";
        outputUri = "";
    }

    private Notification buildNotification(boolean audio) {
        NotificationManager manager =
                (NotificationManager) getSystemService(Context.NOTIFICATION_SERVICE);
        if (manager != null) {
            manager.createNotificationChannel(new NotificationChannel(
                    CHANNEL, "Screen recording", NotificationManager.IMPORTANCE_LOW));
        }
        Intent stop = new Intent(this, ScreenRecordService.class).setAction(ACTION_STOP);
        PendingIntent stopIntent = PendingIntent.getService(this, 1, stop,
                PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        Notification.Builder builder = new Notification.Builder(this, CHANNEL);
        return builder
                .setSmallIcon(getApplicationInfo().icon)
                .setContentTitle(audio ? "Zenex is recording the screen and microphone"
                        : "Zenex is recording the screen")
                .setContentText("Tap Stop to finish and save the MP4 in Movies/" + FOLDER)
                .setOngoing(true)
                .setUsesChronometer(true)
                .setWhen(System.currentTimeMillis())
                .addAction(new Notification.Action.Builder(
                        android.R.drawable.ic_media_pause, "Stop", stopIntent).build())
                .build();
    }

    @Override
    public void onDestroy() {
        if (instance == this) {
            instance = null;
        }
        if (recorder != null || projection != null || recorderStarted) {
            stopping = false;
            stopInternal("service_destroyed");
        }
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
