package dev.phenix.canvas.qtpreview;

import android.app.Activity;
import android.app.Application;
import android.content.Intent;
import android.graphics.Color;
import android.net.Uri;
import android.net.http.SslError;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.view.Gravity;
import android.view.View;
import android.webkit.GeolocationPermissions;
import android.webkit.PermissionRequest;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.SslErrorHandler;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.Button;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;
import android.widget.Toast;

import java.util.HashMap;
import java.util.Locale;
import java.util.regex.Pattern;

/** Owns one official YouTube player, loaded only on explicit Canvas activation. */
public final class YouTubePlayer {
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static final Pattern ID = Pattern.compile("[A-Za-z0-9_-]{11}");
    private static final String YOUTUBE = "www.youtube.com";
    private static final String ORIGIN = "https://" + YOUTUBE;
    private static Player current; // Android UI thread only.
    private static volatile int state; // observed by Qt's UI thread, not a playback signal.

    private YouTubePlayer() {}

    public static void show(Activity activity, String id, int x, int y, int width, int height) {
        if (activity == null || id == null || !ID.matcher(id).matches()) return;
        state = 1;
        MAIN.post(() -> {
            dispose();
            if (activity.isFinishing() || activity.isDestroyed() || !activity.hasWindowFocus()) {
                state = 3;
                return;
            }
            final View content = activity.findViewById(android.R.id.content);
            if (!(content instanceof FrameLayout)) {
                state = 3;
                return;
            }
            final FrameLayout parent = (FrameLayout) content;
            if (!fits(parent, x, y, width, height)) {
                state = 3;
                Toast.makeText(activity, "Make the YouTube frame fully visible and at least 200 × 200.", Toast.LENGTH_SHORT).show();
                return;
            }
            final Player next = new Player(activity, parent, id);
            current = next;
            state = 1;
            next.position(x, y, width, height);
            next.load();
        });
    }

    public static void reposition(Activity activity, int x, int y, int width, int height) {
        MAIN.post(() -> {
            final Player active = current;
            if (active == null || active.activity != activity) return;
            if (!fits(active.parent, x, y, width, height)) {
                dispose();
                return;
            }
            active.position(x, y, width, height);
        });
    }

    public static int status() { return state; }

    public static void close() {
        MAIN.post(YouTubePlayer::dispose);
    }

    private static boolean fits(FrameLayout parent, int x, int y, int width, int height) {
        // The default overview scale is 100; use CSS pixel equivalents rather
        // than accepting a 200-physical-pixel view on a dense display.
        final int min = (int) Math.ceil(200 * parent.getResources().getDisplayMetrics().density);
        return x >= 0 && y >= 0 && width >= min && height >= min
            && (long) x + width <= parent.getWidth() && (long) y + height <= parent.getHeight();
    }

    private static void dispose() {
        final Player old = current;
        current = null;
        state = 0;
        if (old != null) old.dispose();
    }

    private static final class Player implements Application.ActivityLifecycleCallbacks {
        final Activity activity;
        final FrameLayout parent;
        final FrameLayout container;
        final String id;
        final String embedPath;
        WebView browser;

        Player(Activity activity, FrameLayout parent, String id) {
            this.activity = activity;
            this.parent = parent;
            this.id = id;
            this.embedPath = "/embed/" + id;
            container = new FrameLayout(activity);
            container.setBackgroundColor(Color.BLACK);
            activity.getApplication().registerActivityLifecycleCallbacks(this);
        }

        void position(int x, int y, int width, int height) {
            final FrameLayout.LayoutParams layout =
                new FrameLayout.LayoutParams(width, height, Gravity.TOP | Gravity.LEFT);
            layout.leftMargin = x;
            layout.topMargin = y;
            if (container.getParent() == null) parent.addView(container, layout);
            else container.setLayoutParams(layout);
        }

        void load() {
            if (WebView.getCurrentWebViewPackage() == null) {
                unavailable();
                return;
            }
            try {
                browser = new WebView(activity);
                browser.setBackgroundColor(Color.BLACK);
                final WebSettings settings = browser.getSettings();
                settings.setJavaScriptEnabled(true); // Required for the official player, no native JS bridge.
                settings.setDomStorageEnabled(true);
                // This WebView is created only after the user taps Play here.
                // Honor that action without demanding a second tap inside the embed.
                settings.setMediaPlaybackRequiresUserGesture(false);
                settings.setAllowFileAccess(false);
                settings.setAllowContentAccess(false);
                settings.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
                settings.setGeolocationEnabled(false);
                settings.setJavaScriptCanOpenWindowsAutomatically(false);
                settings.setSupportMultipleWindows(false);
                browser.setWebChromeClient(new WebChromeClient() {
                    @Override public void onPermissionRequest(PermissionRequest request) {
                        request.deny();
                    }
                    @Override public void onGeolocationPermissionsShowPrompt(String origin,
                                                                            GeolocationPermissions.Callback callback) {
                        callback.invoke(origin, false, false);
                    }
                });
                browser.setWebViewClient(new WebViewClient() {
                    @Override public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                        if (!request.isForMainFrame()) {
                            return !"https".equals(request.getUrl().getScheme());
                        }
                        final Uri url = request.getUrl();
                        if (isEmbed(url)) return false;
                        // Never let the WebView navigate away from this video.
                        if (request.hasGesture() && isWatchForThisVideo(url)) openExternal();
                        return true;
                    }
                    @Override public void onPageFinished(WebView view, String url) {
                        if (current == Player.this && browser == view && isEmbed(Uri.parse(url))) state = 2;
                    }
                    @Override public void onReceivedError(WebView view, WebResourceRequest req, WebResourceError error) {
                        if (req.isForMainFrame()) MAIN.post(() -> { if (browser == view) unavailable(); });
                    }
                    @Override public void onReceivedHttpError(WebView view, WebResourceRequest req,
                                                              WebResourceResponse error) {
                        if (req.isForMainFrame()) MAIN.post(() -> { if (browser == view) unavailable(); });
                    }
                    @Override public void onReceivedSslError(WebView view, SslErrorHandler handler, SslError error) {
                        handler.cancel();
                        if (isEmbed(Uri.parse(error.getUrl())))
                            MAIN.post(() -> { if (browser == view) unavailable(); });
                    }
                    @Override public boolean onRenderProcessGone(WebView view, RenderProcessGoneDetail detail) {
                        if (browser == view) unavailable();
                        return true;
                    }
                });
                container.addView(browser, new FrameLayout.LayoutParams(
                    FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT));
                // YouTube explicitly requires an HTTPS Referer containing the
                // actual installed application ID, including side-by-side builds.
                final HashMap<String, String> headers = new HashMap<>();
                headers.put("Referer", "https://" + activity.getPackageName().toLowerCase(Locale.ROOT) + "/");
                browser.loadUrl(ORIGIN + embedPath + "?playsinline=1&autoplay=1", headers);
            } catch (RuntimeException unavailableProvider) {
                unavailable();
            }
        }

        private boolean trustedYouTube(Uri url) {
            return "https".equals(url.getScheme()) && YOUTUBE.equals(url.getHost())
                && url.getUserInfo() == null && (url.getPort() == -1 || url.getPort() == 443);
        }

        private boolean isEmbed(Uri url) {
            return trustedYouTube(url) && embedPath.equals(url.getPath());
        }

        private boolean isWatchForThisVideo(Uri url) {
            return trustedYouTube(url) && "/watch".equals(url.getPath()) && id.equals(url.getQueryParameter("v"));
        }

        private void openExternal() {
            final Intent intent = new Intent(Intent.ACTION_VIEW, Uri.parse(ORIGIN + "/watch?v=" + id));
            intent.addCategory(Intent.CATEGORY_BROWSABLE);
            try {
                activity.startActivity(intent);
            } catch (android.content.ActivityNotFoundException missingBrowser) {
                Toast.makeText(activity, "No app can open YouTube.", Toast.LENGTH_SHORT).show();
            }
        }

        private void removeWebView() {
            final WebView view = browser;
            browser = null;
            if (view == null) return;
            container.removeView(view);
            view.destroy();
        }

        private void unavailable() {
            if (current != this) return;
            state = 3;
            removeWebView();
            if (container.getChildCount() != 0) return;
            final LinearLayout message = new LinearLayout(activity);
            message.setOrientation(LinearLayout.VERTICAL);
            message.setGravity(Gravity.CENTER);
            final TextView label = new TextView(activity);
            label.setText("Inline YouTube is unavailable.");
            label.setTextColor(Color.WHITE);
            message.addView(label);
            final Button open = new Button(activity);
            open.setText("Open on YouTube");
            open.setOnClickListener(v -> openExternal());
            message.addView(open);
            container.addView(message, new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT));
        }

        void dispose() {
            activity.getApplication().unregisterActivityLifecycleCallbacks(this);
            removeWebView();
            parent.removeView(container);
        }

        @Override public void onActivityPaused(Activity paused) {
            if (paused == activity && current == this) YouTubePlayer.dispose();
        }
        @Override public void onActivityDestroyed(Activity destroyed) {
            if (destroyed == activity && current == this) YouTubePlayer.dispose();
        }
        @Override public void onActivityCreated(Activity a, Bundle state) {}
        @Override public void onActivityStarted(Activity a) {}
        @Override public void onActivityResumed(Activity a) {}
        @Override public void onActivityStopped(Activity a) {}
        @Override public void onActivitySaveInstanceState(Activity a, Bundle state) {}
    }
}
