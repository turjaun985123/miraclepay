// MiraclePay — HistoryAdapter (Challenge Wave 7).
// RecyclerView adapter over HistoryStore.list(), newest first:
// time, sender, truncated body, outcome badge and failure reason.
package com.miraclepay.app;

import android.content.Context;
import android.text.format.DateUtils;
import android.util.TypedValue;
import android.view.LayoutInflater;
import android.view.View;
import android.view.ViewGroup;
import android.widget.TextView;

import java.util.ArrayList;
import java.util.List;

import androidx.annotation.NonNull;
import androidx.recyclerview.widget.RecyclerView;

public class HistoryAdapter extends RecyclerView.Adapter<HistoryAdapter.Holder> {

    private final List<HistoryStore.Entry> entries = new ArrayList<>();

    public void submitList(List<HistoryStore.Entry> list) {
        entries.clear();
        if (list != null) {
            // Newest first for display; the store keeps oldest first.
            for (int i = list.size() - 1; i >= 0; i--) {
                entries.add(list.get(i));
            }
        }
        notifyDataSetChanged();
    }

    @NonNull
    @Override
    public Holder onCreateViewHolder(@NonNull ViewGroup parent, int viewType) {
        View view = LayoutInflater.from(parent.getContext())
                .inflate(R.layout.item_history, parent, false);
        return new Holder(view);
    }

    @Override
    public void onBindViewHolder(@NonNull Holder holder, int position) {
        HistoryStore.Entry entry = entries.get(position);
        Context context = holder.itemView.getContext();

        String sender = entry.sender == null || entry.sender.trim().isEmpty()
                ? "?" : entry.sender.trim();
        holder.senderText.setText(sender);
        // Full body is stored; the list shows it truncated via
        // maxLines + ellipsize in the layout.
        holder.bodyText.setText(entry.body == null ? "" : entry.body);

        CharSequence when = entry.timestampMillis > 0L
                ? DateUtils.getRelativeTimeSpanString(entry.timestampMillis,
                        System.currentTimeMillis(), DateUtils.MINUTE_IN_MILLIS)
                : "";
        holder.timeText.setText(when);

        int outcomeText;
        int outcomeColor;
        if (HistoryStore.OUTCOME_DELIVERED.equals(entry.outcome)) {
            outcomeText = R.string.history_delivered;
            outcomeColor = com.google.android.material.R.attr.colorPrimary;
        } else if (HistoryStore.OUTCOME_FILTERED.equals(entry.outcome)) {
            outcomeText = R.string.history_filtered;
            outcomeColor = com.google.android.material.R.attr.colorOnSurfaceVariant;
        } else {
            outcomeText = R.string.history_failed;
            outcomeColor = com.google.android.material.R.attr.colorError;
        }
        holder.outcomeText.setText(outcomeText);
        holder.outcomeText.setTextColor(resolveColor(context, outcomeColor));

        boolean hasReason = entry.reason != null && !entry.reason.trim().isEmpty();
        holder.reasonText.setVisibility(hasReason ? View.VISIBLE : View.GONE);
        holder.reasonText.setText(hasReason ? FailureReason.localize(context, entry.reason) : "");
    }

    @Override
    public int getItemCount() {
        return entries.size();
    }

    private static int resolveColor(Context context, int attr) {
        TypedValue value = new TypedValue();
        context.getTheme().resolveAttribute(attr, value, true);
        return value.data;
    }

    static final class Holder extends RecyclerView.ViewHolder {
        final TextView senderText;
        final TextView bodyText;
        final TextView timeText;
        final TextView outcomeText;
        final TextView reasonText;

        Holder(@NonNull View itemView) {
            super(itemView);
            senderText = itemView.findViewById(R.id.historySenderText);
            bodyText = itemView.findViewById(R.id.historyBodyText);
            timeText = itemView.findViewById(R.id.historyTimeText);
            outcomeText = itemView.findViewById(R.id.historyOutcomeText);
            reasonText = itemView.findViewById(R.id.historyReasonText);
        }
    }
}
