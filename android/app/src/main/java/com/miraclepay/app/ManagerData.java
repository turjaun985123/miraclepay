// MiraclePay Wave D — ManagerData.java
// Clean-room implementation. Original code written for MiraclePay.
package com.miraclepay.app;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * Pure-Java model + formatting helpers for the manager panel
 * (matrix E-A7..E-A11, C-3.21). JSON parsing lives in
 * {@link ManagerApi}; everything here is framework-free so it is
 * covered by JVM unit tests.
 *
 * <p>Field names mirror the server exactly (read from
 * {@code crates/domain/src/transaction.rs} and
 * {@code crates/domain/src/user.rs}): a transaction carries
 * {@code amount: {amount_minor, currency}}, a snake_case
 * {@code status}, a {@code gateway} string and an RFC 3339
 * {@code created_at}; a user carries {@code name}, {@code email},
 * a snake_case {@code role} and a {@code suspended} flag.</p>
 */
public final class ManagerData {

    /** One row of {@code GET /api/v1/transactions}. */
    public static final class TransactionItem {
        public final String id;
        public final String gateway;
        /** Snake-case status as sent by the server. */
        public final String status;
        public final long amountMinor;
        /** ISO currency code as sent by the server (e.g. "BDT"). */
        public final String currency;
        /** RFC 3339 timestamp as sent by the server. */
        public final String createdAt;

        public TransactionItem(String id, String gateway, String status,
                               long amountMinor, String currency,
                               String createdAt) {
            this.id = id == null ? "" : id;
            this.gateway = gateway == null ? "" : gateway;
            this.status = status == null ? "" : status;
            this.amountMinor = amountMinor;
            this.currency = currency == null ? "" : currency;
            this.createdAt = createdAt == null ? "" : createdAt;
        }
    }

    /** One row of {@code GET /api/v1/admin/users} (read-only). */
    public static final class UserItem {
        public final String id;
        public final String name;
        public final String email;
        /** Snake-case role as sent by the server. */
        public final String role;
        public final boolean suspended;

        public UserItem(String id, String name, String email,
                        String role, boolean suspended) {
            this.id = id == null ? "" : id;
            this.name = name == null ? "" : name;
            this.email = email == null ? "" : email;
            this.role = role == null ? "" : role;
            this.suspended = suspended;
        }
    }

    /** Which second-factor field a login code belongs in. */
    public enum SecondFactor {
        NONE,
        TOTP,
        RECOVERY
    }

    /**
     * Display order for transaction statuses: the server's
     * {@code TxStatus} lifecycle order. Unknown future statuses are
     * appended after these, in first-seen order, never dropped.
     */
    public static final String[] STATUS_ORDER = {
            "pending", "processing", "completed", "failed",
            "refunded", "partially_refunded", "expired", "cancelled"
    };

    private ManagerData() {
    }

    /**
     * Classifies the single optional login code field: exactly six
     * digits is a TOTP code; anything else non-empty is treated as
     * a one-time recovery code (the server normalises case, dashes
     * and spaces). Empty means no second factor was entered.
     */
    public static SecondFactor classifySecondFactor(String rawCode) {
        if (rawCode == null) {
            return SecondFactor.NONE;
        }
        String code = rawCode.trim();
        if (code.isEmpty()) {
            return SecondFactor.NONE;
        }
        if (code.length() == 6) {
            boolean allDigits = true;
            for (int i = 0; i < code.length(); i++) {
                if (!Character.isDigit(code.charAt(i))) {
                    allDigits = false;
                    break;
                }
            }
            if (allDigits) {
                return SecondFactor.TOTP;
            }
        }
        return SecondFactor.RECOVERY;
    }

    /**
     * Counts transactions by status <em>within the fetched page</em>.
     * This is a summary of what is on screen, not a server
     * aggregate — the UI labels it as such. Only statuses that
     * actually occur are included, in {@link #STATUS_ORDER} order
     * with unknown statuses last.
     */
    public static Map<String, Integer> countByStatus(
            List<TransactionItem> transactions) {
        Map<String, Integer> counts = new LinkedHashMap<>();
        if (transactions == null) {
            return counts;
        }
        Map<String, Integer> raw = new LinkedHashMap<>();
        for (TransactionItem tx : transactions) {
            String status = tx.status.trim().toLowerCase(java.util.Locale.US);
            if (status.isEmpty()) {
                status = "unknown";
            }
            Integer current = raw.get(status);
            raw.put(status, current == null ? 1 : current + 1);
        }
        for (String known : STATUS_ORDER) {
            Integer count = raw.remove(known);
            if (count != null) {
                counts.put(known, count);
            }
        }
        counts.putAll(raw);
        return counts;
    }

    /**
     * Formats a minor-unit amount the way the server models money:
     * every supported currency subdivides into 100 minor units, so
     * {@code 123456} BDT renders as {@code "1,234.56 BDT"}. Grouping
     * is done manually so the result does not depend on the device
     * locale's digit shaping in a financial figure.
     */
    public static String formatAmountMinor(long amountMinor, String currency) {
        boolean negative = amountMinor < 0;
        long absolute = negative ? -amountMinor : amountMinor;
        long major = absolute / 100;
        long minor = absolute % 100;

        String majorDigits = Long.toString(major);
        StringBuilder grouped = new StringBuilder();
        for (int i = 0; i < majorDigits.length(); i++) {
            if (i > 0 && (majorDigits.length() - i) % 3 == 0) {
                grouped.append(',');
            }
            grouped.append(majorDigits.charAt(i));
        }

        StringBuilder out = new StringBuilder();
        if (negative) {
            out.append('-');
        }
        out.append(grouped).append('.');
        if (minor < 10) {
            out.append('0');
        }
        out.append(minor);
        if (currency != null && !currency.trim().isEmpty()) {
            out.append(' ').append(currency.trim());
        }
        return out.toString();
    }

    /** Defensive copy helper for adapters. */
    static <T> List<T> copyOf(List<T> list) {
        return list == null ? new ArrayList<>() : new ArrayList<>(list);
    }
}
