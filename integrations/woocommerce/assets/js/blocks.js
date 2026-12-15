/**
 * MiraclePay — WooCommerce Checkout Blocks payment method
 * (v0.0.9 Wave C).
 *
 * Registers the `miraclepay` payment method with the block
 * checkout. The flow is the same hosted redirect as the classic
 * checkout: the Store API creates the order, WooCommerce calls
 * the gateway's `process_payment()`, and the customer is sent to
 * the MiraclePay hosted pay page; the signed webhook settles the
 * order. No card fields are collected in the block (the gateway
 * declares `has_fields = false`), so the block content is just
 * the gateway description.
 *
 * Written from the public WooCommerce Blocks payment-method
 * registration conventions (`wc.wcBlocksRegistry`).
 */
(function () {
  var registry = window.wc && window.wc.wcBlocksRegistry;
  var settingsApi = window.wc && window.wc.wcSettings;
  if (!registry || !settingsApi) {
    return; // Block checkout not present on this page.
  }
  var settings = settingsApi.getSetting('miraclepay_data', {}) || {};
  var title = settings.title || 'MiraclePay';
  var description = settings.description || 'Pay securely with MiraclePay.';
  var element = window.wp && window.wp.element;

  function Content() {
    if (!element) {
      return null;
    }
    return element.createElement('p', null, description);
  }

  registry.registerPaymentMethod({
    name: 'miraclepay',
    label: title,
    ariaLabel: title,
    content: element ? element.createElement(Content, null) : null,
    edit: element ? element.createElement(Content, null) : null,
    canMakePayment: function () {
      return true;
    },
    supports: {
      features: settings.supports || ['products'],
    },
  });
})();
