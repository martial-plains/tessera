package app.crate.music;

import android.app.Activity;
import android.app.DownloadManager;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.content.SharedPreferences;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Environment;
import android.text.InputType;
import android.view.Gravity;
import android.view.View;
import android.view.inputmethod.EditorInfo;
import android.view.KeyEvent;
import android.webkit.CookieManager;
import android.webkit.DownloadListener;
import android.webkit.JavascriptInterface;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.TextView;
import android.widget.Toast;
import java.net.HttpURLConnection;
import java.net.URL;

/** Shows your Tessera server, and passes what is playing to the notification. */
public class MainActivity extends Activity {
    private static final int PICK = 1;
    static MainActivity open;

    private WebView web;
    private String server;
    private ValueCallback<Uri[]> picking;

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        open = this;
        server = prefs().getString("server", null);
        if (Build.VERSION.SDK_INT >= 33) requestPermissions(new String[] {"android.permission.POST_NOTIFICATIONS"}, 0);
        if (server == null) connect(null); else show();
    }

    private SharedPreferences prefs() {
        return getSharedPreferences("crate", MODE_PRIVATE);
    }

    private int dp(int n) {
        return Math.round(n * getResources().getDisplayMetrics().density);
    }

    /** Asks for the server address. */
    private void connect(String problem) {
        closeWeb();
        LinearLayout box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setGravity(Gravity.CENTER_VERTICAL);
        box.setPadding(dp(28), dp(28), dp(28), dp(28));
        box.setFitsSystemWindows(true);
        TextView title = new TextView(this);
        title.setText("Connect to Tessera");
        title.setTextSize(28);
        TextView about = new TextView(this);
        about.setText(problem != null ? problem : "Enter the address of the computer running Tessera, such as 192.168.1.20");
        about.setPadding(0, dp(8), 0, dp(20));
        final EditText field = new EditText(this);
        field.setHint("192.168.1.20:8765");
        field.setSingleLine(true);
        field.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        field.setImeOptions(EditorInfo.IME_ACTION_GO);
        field.setText(server == null ? "" : server);
        final Button go = new Button(this);
        go.setText("Connect");
        final TextView note = about;
        go.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                final String address = Address.clean(field.getText().toString());
                if (address == null) {
                    note.setText("That is not an address. Try something like 192.168.1.20");
                    return;
                }
                go.setEnabled(false);
                note.setText("Looking for Tessera…");
                new Thread(new Runnable() {
                    public void run() {
                        final boolean found = answers(address);
                        runOnUiThread(new Runnable() {
                            public void run() {
                                if (isDestroyed()) return;
                                go.setEnabled(true);
                                if (found) {
                                    server = address;
                                    prefs().edit().putString("server", address).apply();
                                    show();
                                } else {
                                    note.setText("No Tessera answered at " + address + ". Check that it is running, that it allows other devices, and that this phone is on the same Wi-Fi.");
                                }
                            }
                        });
                    }
                }).start();
            }
        });
        field.setOnEditorActionListener(new TextView.OnEditorActionListener() {
            public boolean onEditorAction(TextView v, int action, KeyEvent e) {
                go.performClick();
                return true;
            }
        });
        box.addView(title);
        box.addView(about);
        box.addView(field);
        box.addView(go);
        setContentView(box);
    }

    private static boolean answers(String address) {
        try {
            HttpURLConnection c = (HttpURLConnection) new URL(address + "/api/me").openConnection();
            c.setConnectTimeout(6000);
            c.setReadTimeout(6000);
            c.setInstanceFollowRedirects(false);
            int code = c.getResponseCode();
            boolean json = String.valueOf(c.getContentType()).startsWith("application/json");
            c.disconnect();
            return code == 200 && json;
        } catch (Exception e) {
            return false;
        }
    }

    private void show() {
        closeWeb();
        web = new WebView(this);
        web.setFitsSystemWindows(true);
        WebSettings s = web.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setMediaPlaybackRequiresUserGesture(false);
        s.setAllowFileAccess(false);
        s.setAllowContentAccess(false);
        web.addJavascriptInterface(new Bridge(), "CrateAndroid");
        web.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                String link = request.getUrl().toString();
                if (Address.same(server, link)) return false;
                // Anything else opens in the browser, so other sites never reach the app.
                try {
                    startActivity(new Intent(Intent.ACTION_VIEW, request.getUrl()));
                } catch (ActivityNotFoundException e) {
                    toast("No app can open that link");
                }
                return true;
            }

            @Override
            public void onReceivedError(WebView view, WebResourceRequest request, WebResourceError error) {
                if (request.isForMainFrame() && view == web) connect("Could not reach " + server + ". Check that Tessera is running and you are on the same Wi-Fi.");
            }
        });
        web.setWebChromeClient(new WebChromeClient() {
            @Override
            public boolean onShowFileChooser(WebView view, ValueCallback<Uri[]> result, FileChooserParams params) {
                if (picking != null) picking.onReceiveValue(null);
                picking = result;
                Intent pick = new Intent(Intent.ACTION_GET_CONTENT).setType("*/*").addCategory(Intent.CATEGORY_OPENABLE);
                try {
                    startActivityForResult(pick, PICK);
                } catch (ActivityNotFoundException e) {
                    picking = null;
                    return false;
                }
                return true;
            }
        });
        web.setDownloadListener(new DownloadListener() {
            public void onDownloadStart(String url, String agent, String disposition, String type, long length) {
                if (!Address.same(server, url)) return;
                DownloadManager.Request r = new DownloadManager.Request(Uri.parse(url));
                String cookie = CookieManager.getInstance().getCookie(url);
                if (cookie != null) r.addRequestHeader("Cookie", cookie);
                r.setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, "crate-backup.db");
                r.setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED);
                try {
                    ((DownloadManager) getSystemService(DOWNLOAD_SERVICE)).enqueue(r);
                    toast("Saving to Downloads");
                } catch (Exception e) {
                    toast("Could not save it. Download the backup from a computer.");
                }
            }
        });
        setContentView(web);
        web.loadUrl(server + "/");
    }

    private void toast(String text) {
        Toast.makeText(this, text, Toast.LENGTH_LONG).show();
    }

    /** What the page may call. */
    private class Bridge {
        @JavascriptInterface
        public void playing(final String title, final String artist, final String art, final boolean on) {
            runOnUiThread(new Runnable() {
                public void run() {
                    PlayerService.update(MainActivity.this, title, artist, art == null || art.isEmpty() ? null : server + art, on);
                }
            });
        }

        @JavascriptInterface
        public void stopped() {
            runOnUiThread(new Runnable() {
                public void run() {
                    PlayerService.end(MainActivity.this);
                }
            });
        }

        @JavascriptInterface
        public void changeServer() {
            runOnUiThread(new Runnable() {
                public void run() {
                    connect(null);
                }
            });
        }
    }

    /** Runs a player function in the page, for the notification and headset buttons. */
    void run(String script) {
        if (web != null) web.evaluateJavascript(script, null);
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        if (request != PICK || picking == null) return;
        picking.onReceiveValue(WebChromeClient.FileChooserParams.parseResult(result, data));
        picking = null;
    }

    @Override
    public void onBackPressed() {
        if (web != null && web.canGoBack()) web.goBack();
        else moveTaskToBack(true); // leaves the music playing
    }

    private void closeWeb() {
        if (web == null) return;
        PlayerService.end(this);
        WebView old = web;
        web = null;
        old.destroy();
    }

    @Override
    protected void onDestroy() {
        closeWeb();
        if (open == this) open = null;
        super.onDestroy();
    }
}
