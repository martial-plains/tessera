package app.crate.music;

import java.net.URI;

/** Turns what someone types into the address of a Tessera server. */
final class Address {
    /** Returns scheme://host:port, or null if it is not an address. */
    static String clean(String typed) {
        String text = typed == null ? "" : typed.trim();
        if (text.isEmpty()) return null;
        boolean bare = !text.contains("://");
        try {
            URI u = new URI(bare ? "http://" + text : text);
            String scheme = u.getScheme().toLowerCase();
            if (!scheme.equals("http") && !scheme.equals("https")) return null;
            if (u.getHost() == null || u.getUserInfo() != null) return null;
            int port = u.getPort();
            if (port == -1 && bare) port = 8765;
            return scheme + "://" + u.getHost().toLowerCase() + (port == -1 ? "" : ":" + port);
        } catch (Exception e) {
            return null;
        }
    }

    /** True if a link stays on the server, so it may open inside the app. */
    static boolean same(String server, String link) {
        return link != null && server != null && (link.equals(server) || link.startsWith(server + "/"));
    }
}
