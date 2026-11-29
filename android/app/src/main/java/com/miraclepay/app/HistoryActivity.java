// MiraclePay — HistoryActivity (Challenge Wave 7).
// Read-only delivered-history screen over HistoryStore: every
// completed forward attempt (delivered / failed / filtered) with
// its time, sender, outcome and failure reason, plus an empty state.
package com.miraclepay.app;

import android.os.Bundle;
import android.view.View;
import android.widget.TextView;

import java.util.List;

import androidx.appcompat.app.ActionBar;
import androidx.appcompat.app.AppCompatActivity;
import androidx.appcompat.widget.Toolbar;
import androidx.recyclerview.widget.LinearLayoutManager;
import androidx.recyclerview.widget.RecyclerView;

public class HistoryActivity extends AppCompatActivity {

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        setContentView(R.layout.activity_history);

        Toolbar toolbar = findViewById(R.id.historyToolbar);
        setSupportActionBar(toolbar);
        ActionBar actionBar = getSupportActionBar();
        if (actionBar != null) {
            actionBar.setDisplayHomeAsUpEnabled(true);
        }

        TextView emptyText = findViewById(R.id.historyEmptyText);
        RecyclerView list = findViewById(R.id.historyList);
        HistoryAdapter adapter = new HistoryAdapter();
        list.setLayoutManager(new LinearLayoutManager(this));
        list.setAdapter(adapter);

        List<HistoryStore.Entry> entries = new HistoryStore(this).list();
        boolean empty = entries.isEmpty();
        emptyText.setVisibility(empty ? View.VISIBLE : View.GONE);
        list.setVisibility(empty ? View.GONE : View.VISIBLE);
        if (!empty) {
            adapter.submitList(entries);
        }
    }

    @Override
    public boolean onSupportNavigateUp() {
        finish();
        return true;
    }
}
