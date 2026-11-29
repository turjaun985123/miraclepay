// MiraclePay — HistoryStore.java (Challenge Wave 7)
// Clean-room implementation. Original code written for MiraclePay.
package com.miraclepay.app;

import android.content.Context;
import android.content.SharedPreferences;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.util.ArrayList;
import java.util.List;

/**
 * Delivered-history store (Challenge Wave 7).
 *
 * <p>Follows {@link OutboxStore}'s persistence approach: a JSON array
 * in its own SharedPreferences file. Where the outbox holds messages
 * still needing attention (and drops them on delivery), this store
 * keeps a bounded log of every <em>completed</em> forward attempt —
 * delivered, permanently failed, or filtered by the sender filter —
 * so the user can answer "did that payment SMS actually go through?"
 *
 * <p>Bodies are stored in full (they are the user's own SMS on the
 * user's own phone); the history UI displays them truncated. The
 * store is capped at {@link #MAX_ENTRIES} entries, oldest dropped
 * first (FIFO).
 */
public final class HistoryStore {

    /** SharedPreferences file for the history log. */
    public static final String PREFS_NAME = "miraclepay_history";

    private static final String KEY_ENTRIES = "entries";
    private static final int MAX_ENTRIES = 200;

    /** Outcome: the backend accepted the message. */
    public static final String OUTCOME_DELIVERED = "delivered";
    /** Outcome: the forward failed permanently (no retry pending). */
    public static final String OUTCOME_FAILED = "failed";
    /** Outcome: skipped by the allowed-senders filter. */
    public static final String OUTCOME_FILTERED = "filtered";

    /** One completed forward attempt. */
    public static final class Entry {
        public final String sender;
        public final String body;
        public final String outcome;
        public final String reason;
        public final long timestampMillis;

        Entry(String sender, String body, String outcome, String reason,
              long timestampMillis) {
            this.sender = sender;
            this.body = body;
            this.outcome = outcome;
            this.reason = reason;
            this.timestampMillis = timestampMillis;
        }
    }

    private final SharedPreferences prefs;

    public HistoryStore(Context context) {
        this.prefs = context.getApplicationContext()
                .getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE);
    }

    /** Append one completed attempt; oldest entries drop past the cap. */
    public synchronized void record(String sender, String body, String outcome,
                                    String reason) {
        List<Entry> entries = list();
        entries.add(new Entry(
                sender == null ? "" : sender,
                body == null ? "" : body,
                outcome,
                reason == null ? "" : reason,
                System.currentTimeMillis()));
        while (entries.size() > MAX_ENTRIES) {
            entries.remove(0);
        }
        save(entries);
    }

    /** All entries, oldest first. */
    public synchronized List<Entry> list() {
        List<Entry> out = new ArrayList<>();
        String raw = prefs.getString(KEY_ENTRIES, "[]");
        try {
            JSONArray array = new JSONArray(raw);
            for (int i = 0; i < array.length(); i++) {
                JSONObject obj = array.getJSONObject(i);
                out.add(new Entry(
                        obj.optString("sender", ""),
                        obj.optString("body", ""),
                        obj.optString("outcome", OUTCOME_FAILED),
                        obj.optString("reason", ""),
                        obj.optLong("timestamp", 0L)));
            }
        } catch (JSONException e) {
            // A corrupt store must not wedge forwarding: start clean.
            return new ArrayList<>();
        }
        return out;
    }

    private void save(List<Entry> entries) {
        JSONArray array = new JSONArray();
        for (Entry entry : entries) {
            JSONObject obj = new JSONObject();
            try {
                obj.put("sender", entry.sender);
                obj.put("body", entry.body);
                obj.put("outcome", entry.outcome);
                obj.put("reason", entry.reason);
                obj.put("timestamp", entry.timestampMillis);
            } catch (JSONException ignored) {
                // Field names are constants; this cannot happen.
            }
            array.put(obj);
        }
        prefs.edit().putString(KEY_ENTRIES, array.toString()).apply();
    }
}
