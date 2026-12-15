<?php

declare(strict_types=1);

/**
 * Namespaced WooCommerce stubs for the HPOS / Checkout Blocks
 * surface (v0.0.9 Wave C), kept in their own file because
 * bracketed namespace blocks cannot follow the unbracketed
 * global stubs in stubs.php.
 */

namespace Automattic\WooCommerce\Utilities {
    /** Records declare_compatibility() calls for assertions. */
    class FeaturesUtil
    {
        public static function declare_compatibility(string $feature, string $file, bool $compatible): void
        {
            $GLOBALS['wc_compatibility_declarations'][] = [$feature, $file, $compatible];
        }
    }
}

namespace Automattic\WooCommerce\Blocks\Payments\Integrations {
    /**
     * Minimal stand-in for WooCommerce Blocks'
     * AbstractPaymentMethodType: the settings property and the
     * abstract surface the plugin implements.
     */
    abstract class AbstractPaymentMethodType
    {
        /** @var string */
        protected $name = '';

        /** @var array<string, mixed> */
        protected $settings = [];

        abstract public function initialize();

        abstract public function is_active();

        /** @return string[] */
        abstract public function get_payment_method_script_handles();

        /** @return array<string, mixed> */
        abstract public function get_payment_method_data();
    }
}
