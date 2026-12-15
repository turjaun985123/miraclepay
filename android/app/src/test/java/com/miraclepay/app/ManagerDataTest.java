// MiraclePay Wave D — ManagerDataTest.java
// JVM unit tests for the manager panel's pure helpers: second
// factor classification, page summary counting, amount formatting.
package com.miraclepay.app;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;

import java.util.Arrays;
import java.util.Collections;
import java.util.Map;

import org.junit.Test;

public class ManagerDataTest {

    @Test
    public void classifySecondFactor() {
        assertEquals(ManagerData.SecondFactor.NONE,
                ManagerData.classifySecondFactor(null));
        assertEquals(ManagerData.SecondFactor.NONE,
                ManagerData.classifySecondFactor("  "));
        assertEquals(ManagerData.SecondFactor.TOTP,
                ManagerData.classifySecondFactor("123456"));
        assertEquals(ManagerData.SecondFactor.TOTP,
                ManagerData.classifySecondFactor(" 042069 "));
        assertEquals(ManagerData.SecondFactor.RECOVERY,
                ManagerData.classifySecondFactor("ABCD-EFGH"));
        assertEquals(ManagerData.SecondFactor.RECOVERY,
                ManagerData.classifySecondFactor("12345"));
        assertEquals(ManagerData.SecondFactor.RECOVERY,
                ManagerData.classifySecondFactor("1234567"));
    }

    private static ManagerData.TransactionItem tx(String status) {
        return new ManagerData.TransactionItem(
                "tx_1", "bkash", status, 100, "BDT",
                "2026-12-15T10:00:00Z");
    }

    @Test
    public void countByStatusOrdersAndKeepsUnknown() {
        Map<String, Integer> counts = ManagerData.countByStatus(Arrays.asList(
                tx("completed"), tx("pending"), tx("completed"),
                tx("some_future_status"), tx("failed"), tx("")));
        assertEquals(Integer.valueOf(1), counts.get("pending"));
        assertEquals(Integer.valueOf(2), counts.get("completed"));
        assertEquals(Integer.valueOf(1), counts.get("failed"));
        assertEquals(Integer.valueOf(1), counts.get("some_future_status"));
        assertEquals(Integer.valueOf(1), counts.get("unknown"));
        // Known statuses come first, in lifecycle order.
        assertEquals("pending", counts.keySet().iterator().next());
        assertTrue(ManagerData.countByStatus(null).isEmpty());
        assertTrue(ManagerData.countByStatus(
                Collections.<ManagerData.TransactionItem>emptyList()).isEmpty());
    }

    @Test
    public void formatAmountMinor() {
        assertEquals("0.00 BDT", ManagerData.formatAmountMinor(0, "BDT"));
        assertEquals("0.05 BDT", ManagerData.formatAmountMinor(5, "BDT"));
        assertEquals("1.00 BDT", ManagerData.formatAmountMinor(100, "BDT"));
        assertEquals("1,234.56 BDT",
                ManagerData.formatAmountMinor(123456, "BDT"));
        assertEquals("1,000,000.00 USD",
                ManagerData.formatAmountMinor(100000000L, "USD"));
        assertEquals("-12.34 BDT",
                ManagerData.formatAmountMinor(-1234, "BDT"));
        assertEquals("9.99", ManagerData.formatAmountMinor(999, ""));
        assertEquals("9.99", ManagerData.formatAmountMinor(999, null));
    }
}
