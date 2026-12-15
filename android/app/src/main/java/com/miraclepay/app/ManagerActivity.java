// MiraclePay Wave D — ManagerActivity.java
// Clean-room implementation. Original code written for MiraclePay.
//
// Manager panel (matrix E-A7..E-A11, C-3.21): sign in to the
// operator's own MiraclePay server from the phone and see
// transactions, a summary counted from the fetched page, and — for
// admins — a read-only users list. The JWT and refresh token are
// stored encrypted via ConfigStore (C-15.11); logout clears them
// locally and revokes the refresh token server-side best-effort.
//
// Honest states throughout: a 401 (after one refresh attempt)
// returns to the login form with a session-expired message, a 403
// on the users endpoint shows "admin access required", and the
// summary is labelled as counts from the transactions on screen,
// never presented as a server aggregate.
package com.miraclepay.app;

import android.os.Bundle;
import android.view.View;
import android.widget.Button;
import android.widget.EditText;
import android.widget.TextView;

import com.google.android.material.snackbar.Snackbar;
import com.google.android.material.textfield.TextInputLayout;

import java.util.List;
import java.util.Map;

import androidx.appcompat.app.ActionBar;
import androidx.appcompat.app.AppCompatActivity;
import androidx.appcompat.widget.Toolbar;
import androidx.recyclerview.widget.LinearLayoutManager;
import androidx.recyclerview.widget.RecyclerView;

public class ManagerActivity extends AppCompatActivity {

    private ConfigStore configStore;

    private TextView storageWarning;
    private View loginSection;
    private View panelSection;

    private TextInputLayout serverUrlLayout;
    private EditText serverUrlEdit;
    private EditText emailEdit;
    private EditText passwordEdit;
    private EditText codeEdit;
    private TextView loginError;
    private View loginProgress;
    private Button loginButton;

    private TextView signedInText;
    private TextView summaryText;
    private Button refreshButton;
    private Button logoutButton;
    private View panelProgress;
    private TextView txStateText;
    private RecyclerView txList;
    private ManagerTransactionAdapter txAdapter;
    private TextView usersStateText;
    private RecyclerView usersList;
    private ManagerUserAdapter usersAdapter;

    /** Guards against overlapping login/refresh/load operations. */
    private boolean busy;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        setContentView(R.layout.activity_manager);

        Toolbar toolbar = findViewById(R.id.managerToolbar);
        setSupportActionBar(toolbar);
        ActionBar actionBar = getSupportActionBar();
        if (actionBar != null) {
            actionBar.setDisplayHomeAsUpEnabled(true);
        }

        configStore = new ConfigStore(this);

        storageWarning = findViewById(R.id.managerStorageWarning);
        loginSection = findViewById(R.id.managerLoginSection);
        panelSection = findViewById(R.id.managerPanelSection);

        serverUrlLayout = findViewById(R.id.managerServerUrlLayout);
        serverUrlEdit = findViewById(R.id.managerServerUrlEdit);
        emailEdit = findViewById(R.id.managerEmailEdit);
        passwordEdit = findViewById(R.id.managerPasswordEdit);
        codeEdit = findViewById(R.id.managerCodeEdit);
        loginError = findViewById(R.id.managerLoginError);
        loginProgress = findViewById(R.id.managerLoginProgress);
        loginButton = findViewById(R.id.managerLoginButton);

        signedInText = findViewById(R.id.managerSignedInText);
        summaryText = findViewById(R.id.managerSummaryText);
        refreshButton = findViewById(R.id.managerRefreshButton);
        logoutButton = findViewById(R.id.managerLogoutButton);
        panelProgress = findViewById(R.id.managerPanelProgress);
        txStateText = findViewById(R.id.managerTxStateText);
        txList = findViewById(R.id.managerTxList);
        txAdapter = new ManagerTransactionAdapter();
        txList.setLayoutManager(new LinearLayoutManager(this));
        txList.setAdapter(txAdapter);
        usersStateText = findViewById(R.id.managerUsersStateText);
        usersList = findViewById(R.id.managerUsersList);
        usersAdapter = new ManagerUserAdapter();
        usersList.setLayoutManager(new LinearLayoutManager(this));
        usersList.setAdapter(usersAdapter);

        // Prefill: the manager server URL from the last sign-in,
        // else the forwarder's configured server (unless it is
        // still the shipped placeholder).
        String prefill = configStore.getManagerServerUrl();
        if (prefill.isEmpty()) {
            String forwarderUrl = configStore.getServerUrl();
            if (!forwarderUrl.isEmpty()
                    && !ConfigStore.DEFAULT_SERVER_URL.equals(forwarderUrl)) {
                prefill = forwarderUrl;
            }
        }
        serverUrlEdit.setText(prefill);
        emailEdit.setText(configStore.getManagerEmail());

        loginButton.setOnClickListener(v -> login());
        refreshButton.setOnClickListener(v -> loadPanel());
        logoutButton.setOnClickListener(v -> logout());

        refreshStorageWarning();
        if (!configStore.getManagerToken().isEmpty()) {
            showPanel();
            loadPanel();
        } else {
            showLogin(null);
        }
    }

    @Override
    public boolean onSupportNavigateUp() {
        finish();
        return true;
    }

    // ------------------------------------------------------------------
    // Login / logout
    // ------------------------------------------------------------------

    private void login() {
        if (busy) {
            return;
        }
        String serverUrl = textOf(serverUrlEdit);
        String email = textOf(emailEdit);
        String password = passwordEdit.getText() == null
                ? "" : passwordEdit.getText().toString();
        String code = textOf(codeEdit);

        // https required (http only for loopback): see
        // PairingPayload.isValidServerUrl for why.
        if (!PairingPayload.isValidServerUrl(serverUrl)) {
            serverUrlLayout.setError(getString(R.string.server_url_error));
            serverUrlEdit.requestFocus();
            return;
        }
        serverUrlLayout.setError(null);
        if (email.isEmpty() || password.isEmpty()) {
            showLoginError(getString(R.string.manager_email_password_required));
            return;
        }

        setBusy(true);
        hideLoginError();
        new Thread(() -> {
            ManagerApi.SessionResult session = ManagerApi.login(
                    serverUrl, email, password, code);
            runOnUiThread(() -> {
                setBusy(false);
                if (isFinishing() || isDestroyed()) {
                    return;
                }
                if (!session.result.success) {
                    showLoginError(loginErrorText(session.result));
                    refreshStorageWarning();
                    return;
                }
                boolean stored = configStore.saveManagerSession(
                        serverUrl, session.token, session.refreshToken,
                        session.email.isEmpty() ? email : session.email,
                        session.role);
                if (!stored) {
                    // The server accepted the sign-in but the token
                    // could not be stored encrypted. Say so instead
                    // of keeping a plaintext or memory-only session
                    // the user did not ask for.
                    showLoginError(getString(
                            R.string.manager_token_storage_failed));
                    refreshStorageWarning();
                    return;
                }
                passwordEdit.setText("");
                codeEdit.setText("");
                refreshStorageWarning();
                showPanel();
                loadPanel();
            });
        }, "miraclepay-manager-login").start();
    }

    /** Maps the server's stable error codes to honest login text. */
    private String loginErrorText(ManagerApi.Result result) {
        if ("totp_required".equals(result.errorCode)) {
            return getString(R.string.manager_login_totp_required);
        }
        if ("totp_invalid".equals(result.errorCode)) {
            return getString(R.string.manager_login_totp_invalid);
        }
        if (result.statusCode == 401) {
            return getString(R.string.manager_login_failed);
        }
        if (result.statusCode == ManagerApi.NO_STATUS) {
            return getString(R.string.manager_network_error);
        }
        if (result.errorMessage != null && !result.errorMessage.isEmpty()
                && !"unauthorized".equals(result.errorMessage)) {
            // e.g. 403 "account suspended — contact support": the
            // server's own words are the honest message.
            return getString(R.string.manager_login_failed_reason,
                    result.errorMessage);
        }
        return getString(R.string.manager_login_failed);
    }

    private void logout() {
        String serverUrl = configStore.getManagerServerUrl();
        String refreshToken = configStore.getManagerRefreshToken();
        // Clear local storage first: logout must work even when the
        // server is unreachable. Revocation is best-effort after.
        configStore.clearManagerSession();
        if (!refreshToken.isEmpty()) {
            new Thread(() -> ManagerApi.logout(serverUrl, refreshToken),
                    "miraclepay-manager-logout").start();
        }
        passwordEdit.setText("");
        codeEdit.setText("");
        showLogin(null);
        showSnackbar(getString(R.string.manager_logged_out));
    }

    // ------------------------------------------------------------------
    // Panel loading
    // ------------------------------------------------------------------

    private void loadPanel() {
        if (busy) {
            return;
        }
        String serverUrl = configStore.getManagerServerUrl();
        String token = configStore.getManagerToken();
        if (serverUrl.isEmpty() || token.isEmpty()) {
            showLogin(getString(R.string.manager_session_expired));
            return;
        }
        setBusy(true);
        new Thread(() -> {
            LoadOutcome outcome = loadOnce(serverUrl, token);
            if (outcome.sessionExpired) {
                // One refresh attempt, then give up honestly.
                String refreshToken = configStore.getManagerRefreshToken();
                if (!refreshToken.isEmpty()) {
                    ManagerApi.SessionResult refreshed =
                            ManagerApi.refresh(serverUrl, refreshToken);
                    if (refreshed.result.success
                            && configStore.saveManagerSession(
                                    serverUrl, refreshed.token,
                                    refreshed.refreshToken,
                                    refreshed.email.isEmpty()
                                            ? configStore.getManagerEmail()
                                            : refreshed.email,
                                    refreshed.role.isEmpty()
                                            ? configStore.getManagerRole()
                                            : refreshed.role)) {
                        outcome = loadOnce(serverUrl, refreshed.token);
                    }
                }
            }
            final LoadOutcome finalOutcome = outcome;
            runOnUiThread(() -> {
                setBusy(false);
                if (isFinishing() || isDestroyed()) {
                    return;
                }
                refreshStorageWarning();
                if (finalOutcome.sessionExpired) {
                    configStore.clearManagerSession();
                    showLogin(getString(R.string.manager_session_expired));
                    return;
                }
                renderTransactions(finalOutcome.transactions);
                renderUsers(finalOutcome.users);
            });
        }, "miraclepay-manager-load").start();
    }

    private static final class LoadOutcome {
        boolean sessionExpired;
        ManagerApi.TransactionsResult transactions;
        ManagerApi.UsersResult users;
    }

    /** Fetches transactions + users; 401 on transactions = expired. */
    private LoadOutcome loadOnce(String serverUrl, String token) {
        LoadOutcome outcome = new LoadOutcome();
        outcome.transactions = ManagerApi.fetchTransactions(serverUrl, token);
        if (outcome.transactions.result.statusCode == 401) {
            outcome.sessionExpired = true;
            return outcome;
        }
        outcome.users = ManagerApi.fetchUsers(serverUrl, token);
        if (outcome.users.result.statusCode == 401) {
            outcome.sessionExpired = true;
        }
        return outcome;
    }

    private void renderTransactions(ManagerApi.TransactionsResult fetched) {
        if (fetched == null || !fetched.result.success) {
            txList.setVisibility(View.GONE);
            txStateText.setText(loadErrorText(
                    fetched == null ? null : fetched.result));
            txStateText.setVisibility(View.VISIBLE);
            summaryText.setText(R.string.manager_summary_unavailable);
            return;
        }
        List<ManagerData.TransactionItem> transactions = fetched.transactions;
        renderSummary(transactions);
        if (transactions.isEmpty()) {
            txList.setVisibility(View.GONE);
            txStateText.setText(R.string.manager_tx_empty);
            txStateText.setVisibility(View.VISIBLE);
        } else {
            txStateText.setVisibility(View.GONE);
            txList.setVisibility(View.VISIBLE);
            txAdapter.submitList(transactions);
        }
    }

    /**
     * Activity summary counted from the fetched page only, labelled
     * as such — the server aggregate endpoints are admin/dashboard
     * surfaces this screen does not pretend to reproduce.
     */
    private void renderSummary(List<ManagerData.TransactionItem> transactions) {
        StringBuilder text = new StringBuilder();
        text.append(getResources().getQuantityString(
                R.plurals.manager_summary_note,
                transactions.size(), transactions.size()));
        for (Map.Entry<String, Integer> entry
                : ManagerData.countByStatus(transactions).entrySet()) {
            text.append('\n').append(getString(
                    R.string.manager_summary_status,
                    ManagerTransactionAdapter.statusLabel(this, entry.getKey()),
                    entry.getValue()));
        }
        summaryText.setText(text.toString());
    }

    private void renderUsers(ManagerApi.UsersResult fetched) {
        if (fetched != null && fetched.result.statusCode == 403) {
            usersList.setVisibility(View.GONE);
            usersStateText.setText(R.string.manager_admin_required);
            usersStateText.setVisibility(View.VISIBLE);
            return;
        }
        if (fetched == null || !fetched.result.success) {
            usersList.setVisibility(View.GONE);
            usersStateText.setText(loadErrorText(
                    fetched == null ? null : fetched.result));
            usersStateText.setVisibility(View.VISIBLE);
            return;
        }
        if (fetched.users.isEmpty()) {
            usersList.setVisibility(View.GONE);
            usersStateText.setText(R.string.manager_users_empty);
            usersStateText.setVisibility(View.VISIBLE);
        } else {
            usersStateText.setVisibility(View.GONE);
            usersList.setVisibility(View.VISIBLE);
            usersAdapter.submitList(fetched.users);
        }
    }

    private String loadErrorText(ManagerApi.Result result) {
        if (result == null
                || result.statusCode == ManagerApi.NO_STATUS) {
            return getString(R.string.manager_network_error);
        }
        if (result.errorMessage != null && !result.errorMessage.isEmpty()) {
            return getString(R.string.manager_load_failed,
                    result.errorMessage);
        }
        return getString(R.string.manager_load_failed_http,
                result.statusCode);
    }

    // ------------------------------------------------------------------
    // View state helpers
    // ------------------------------------------------------------------

    private void showLogin(String message) {
        panelSection.setVisibility(View.GONE);
        loginSection.setVisibility(View.VISIBLE);
        if (message == null) {
            hideLoginError();
        } else {
            showLoginError(message);
        }
        refreshStorageWarning();
    }

    private void showPanel() {
        loginSection.setVisibility(View.GONE);
        panelSection.setVisibility(View.VISIBLE);
        String email = configStore.getManagerEmail();
        String role = ManagerUserAdapter.roleLabel(
                this, configStore.getManagerRole());
        signedInText.setText(role.isEmpty()
                ? getString(R.string.manager_signed_in, email)
                : getString(R.string.manager_signed_in_as, email, role));
    }

    private void setBusy(boolean value) {
        busy = value;
        loginButton.setEnabled(!value);
        refreshButton.setEnabled(!value);
        logoutButton.setEnabled(!value);
        loginProgress.setVisibility(value
                && loginSection.getVisibility() == View.VISIBLE
                ? View.VISIBLE : View.GONE);
        panelProgress.setVisibility(value
                && panelSection.getVisibility() == View.VISIBLE
                ? View.VISIBLE : View.GONE);
    }

    private void showLoginError(String message) {
        loginError.setText(message);
        loginError.setVisibility(View.VISIBLE);
    }

    private void hideLoginError() {
        loginError.setVisibility(View.GONE);
    }

    private void refreshStorageWarning() {
        storageWarning.setVisibility(
                configStore.hasCredentialStorageError()
                        ? View.VISIBLE : View.GONE);
    }

    private void showSnackbar(String message) {
        Snackbar.make(findViewById(android.R.id.content), message,
                Snackbar.LENGTH_LONG).show();
    }

    private static String textOf(EditText edit) {
        CharSequence text = edit.getText();
        return text == null ? "" : text.toString().trim();
    }
}
