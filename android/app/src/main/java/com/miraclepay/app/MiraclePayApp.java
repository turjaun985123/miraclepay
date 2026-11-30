// MiraclePay v0.0.8 (W6) — MiraclePayApp.java
// Clean-room implementation. Original code written for MiraclePay.
package com.miraclepay.app;

import android.app.Application;

import com.google.android.material.color.DynamicColors;

/**
 * Application entry point (v0.0.8 W6).
 *
 * <p>Applies Material You dynamic colour on API 31+ via the Material
 * library's {@link DynamicColors}: every activity gets a dynamic
 * colour scheme derived from the user's wallpaper when the device
 * supports it. Below API 31, and on devices where dynamic colour is
 * unavailable, {@code applyToActivitiesIfAvailable} is a no-op and
 * the existing token palette (values/colors.xml +
 * values-night/colors.xml, DayNight theme) applies unchanged.
 */
public class MiraclePayApp extends Application {

    @Override
    public void onCreate() {
        super.onCreate();
        DynamicColors.applyToActivitiesIfAvailable(this);
    }
}
