// MiraclePay Wave D — ManagerTransactionAdapter.java
// Clean-room implementation. Original code written for MiraclePay.
package com.miraclepay.app;

import android.content.Context;
import android.util.TypedValue;
import android.view.LayoutInflater;
import android.view.View;
import android.view.ViewGroup;
import android.widget.TextView;

import java.text.ParseException;
import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.List;
import java.util.Locale;
import java.util.TimeZone;

import androidx.annotation.NonNull;
import androidx.recyclerview.widget.RecyclerView;

/**
 * RecyclerView adapter for the manager panel's transaction list:
 * amount + currency, localised status, gateway and local time.
 * The server returns newest first; that order is kept.
 */
public class ManagerTransactionAdapter
        extends RecyclerView.Adapter<ManagerTransactionAdapter.Holder> {

    private final List<ManagerData.TransactionItem> entries =
            new java.util.ArrayList<>();

    public void submitList(List<ManagerData.TransactionItem> list) {
        entries.clear();
        entries.addAll(ManagerData.copyOf(list));
        notifyDataSetChanged();
    }

    @NonNull
    @Override
    public Holder onCreateViewHolder(@NonNull ViewGroup parent, int viewType) {
        View view = LayoutInflater.from(parent.getContext())
                .inflate(R.layout.item_manager_transaction, parent, false);
        return new Holder(view);
    }

    @Override
    public void onBindViewHolder(@NonNull Holder holder, int position) {
        ManagerData.TransactionItem tx = entries.get(position);
        Context context = holder.itemView.getContext();

        holder.amountText.setText(ManagerData.formatAmountMinor(
                tx.amountMinor, tx.currency));

        holder.statusText.setText(statusLabel(context, tx.status));
        holder.statusText.setTextColor(resolveColor(context,
                statusColorAttr(tx.status)));

        String gateway = tx.gateway.trim().isEmpty() ? "—" : tx.gateway.trim();
        String when = formatCreatedAt(tx.createdAt);
        holder.detailText.setText(when.isEmpty()
                ? gateway
                : context.getString(R.string.manager_tx_detail, gateway, when));
        holder.idText.setText(tx.id);
    }

    @Override
    public int getItemCount() {
        return entries.size();
    }

    /** Localised label for a server status; unknown values shown raw. */
    static String statusLabel(Context context, String status) {
        if (status == null) {
            return "";
        }
        switch (status.trim().toLowerCase(Locale.US)) {
            case "pending":
                return context.getString(R.string.tx_status_pending);
            case "processing":
                return context.getString(R.string.tx_status_processing);
            case "completed":
                return context.getString(R.string.tx_status_completed);
            case "failed":
                return context.getString(R.string.tx_status_failed);
            case "refunded":
                return context.getString(R.string.tx_status_refunded);
            case "partially_refunded":
                return context.getString(R.string.tx_status_partially_refunded);
            case "expired":
                return context.getString(R.string.tx_status_expired);
            case "cancelled":
                return context.getString(R.string.tx_status_cancelled);
            default:
                return status;
        }
    }

    private static int statusColorAttr(String status) {
        if (status == null) {
            return com.google.android.material.R.attr.colorOnSurfaceVariant;
        }
        switch (status.trim().toLowerCase(Locale.US)) {
            case "completed":
                return com.google.android.material.R.attr.colorPrimary;
            case "failed":
            case "expired":
            case "cancelled":
                return com.google.android.material.R.attr.colorError;
            default:
                return com.google.android.material.R.attr.colorOnSurfaceVariant;
        }
    }

    /**
     * Formats the server's RFC 3339 {@code created_at} in local time.
     * Parsed by hand (first 19 chars + optional UTC offset) instead
     * of SimpleDateFormat "XXX" patterns, which need API 24+ and
     * choke on chrono's 6-digit fractional seconds. Falls back to
     * the raw value when it does not parse, so the row never shows
     * a fabricated time.
     */
    static String formatCreatedAt(String createdAt) {
        if (createdAt == null || createdAt.trim().isEmpty()) {
            return "";
        }
        String raw = createdAt.trim();
        try {
            if (raw.length() < 19 || raw.charAt(10) != 'T') {
                throw new ParseException(raw, 0);
            }
            SimpleDateFormat parser = new SimpleDateFormat(
                    "yyyy-MM-dd'T'HH:mm:ss", Locale.US);
            parser.setTimeZone(TimeZone.getTimeZone("UTC"));
            parser.setLenient(false);
            Date parsed = parser.parse(raw.substring(0, 19));
            if (parsed == null) {
                throw new ParseException(raw, 0);
            }
            long millis = parsed.getTime() - offsetMillis(raw.substring(19));
            return new SimpleDateFormat("yyyy-MM-dd HH:mm", Locale.getDefault())
                    .format(new Date(millis));
        } catch (ParseException | RuntimeException e) {
            return raw.length() > 16
                    ? raw.substring(0, 16).replace('T', ' ') : raw;
        }
    }

    /**
     * UTC offset after the seconds field: "", ".123456Z", "Z",
     * "+06:00", "-05:30" and friends. Returns 0 for Z / absent,
     * which is what the server (chrono Utc) emits.
     */
    private static long offsetMillis(String suffix) throws ParseException {
        String rest = suffix;
        if (rest.startsWith(".")) {
            int i = 1;
            while (i < rest.length() && Character.isDigit(rest.charAt(i))) {
                i++;
            }
            rest = rest.substring(i);
        }
        if (rest.isEmpty() || "Z".equals(rest) || "z".equals(rest)) {
            return 0L;
        }
        if (rest.length() != 6
                || (rest.charAt(0) != '+' && rest.charAt(0) != '-')
                || rest.charAt(3) != ':') {
            throw new ParseException(suffix, 0);
        }
        int hours = Integer.parseInt(rest.substring(1, 3));
        int minutes = Integer.parseInt(rest.substring(4, 6));
        long offset = (hours * 60L + minutes) * 60_000L;
        return rest.charAt(0) == '-' ? -offset : offset;
    }

    private static int resolveColor(Context context, int attr) {
        TypedValue value = new TypedValue();
        context.getTheme().resolveAttribute(attr, value, true);
        return value.data;
    }

    static final class Holder extends RecyclerView.ViewHolder {
        final TextView amountText;
        final TextView statusText;
        final TextView detailText;
        final TextView idText;

        Holder(@NonNull View itemView) {
            super(itemView);
            amountText = itemView.findViewById(R.id.managerTxAmountText);
            statusText = itemView.findViewById(R.id.managerTxStatusText);
            detailText = itemView.findViewById(R.id.managerTxDetailText);
            idText = itemView.findViewById(R.id.managerTxIdText);
        }
    }
}
