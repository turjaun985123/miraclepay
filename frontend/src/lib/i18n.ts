/**
 * Minimal i18n for the customer-facing pages (Wave 22).
 *
 * English is the source language; Bangla (bn) translations cover
 * the public pay page and the hosted checkout — the two pages a
 * Bangladeshi customer actually sees. Dashboard/admin pages remain
 * English in v0.0.1 (noted in WAVES.md).
 *
 * Usage: mark static strings with `data-i18n="key"`, call
 * `applyI18n()` on page load, and use `t('key')` for strings set
 * from script. The choice persists in localStorage (`mp-lang`) and
 * `document.documentElement.lang` is kept in sync for screen
 * readers and browser translation.
 */

export type Lang = 'en' | 'bn';

const STRINGS: Record<string, { en: string; bn: string }> = {
  // Public pay page
  pay_loading: { en: 'Loading payment link…', bn: 'পেমেন্ট লিংক লোড হচ্ছে…' },
  pay_error_heading: {
    en: 'This payment link can’t be used',
    bn: 'এই পেমেন্ট লিংকটি ব্যবহার করা যাচ্ছে না',
  },
  pay_error_hint: {
    en: 'The link may be inactive, expired, or fully used. Please ask the merchant for a fresh link.',
    bn: 'লিংকটি নিষ্ক্রিয়, মেয়াদোত্তীর্ণ বা সম্পূর্ণ ব্যবহৃত হতে পারে। অনুগ্রহ করে বিক্রেতার কাছ থেকে নতুন একটি লিংক নিন।',
  },
  pay_title_default: { en: 'Payment', bn: 'পেমেন্ট' },
  pay_amount: { en: 'Amount', bn: 'পরিমাণ' },
  pay_phone: { en: 'Phone number', bn: 'ফোন নম্বর' },
  pay_email: { en: 'Email address', bn: 'ইমেইল ঠিকানা' },
  pay_with: { en: 'Pay with', bn: 'যেভাবে পেমেন্ট করবেন' },
  pay_now: { en: 'Pay now', bn: 'এখনই পেমেন্ট করুন' },
  pay_now_amount: { en: 'Pay {amount}', bn: '{amount} পেমেন্ট করুন' },
  pay_amount_hint: {
    en: 'Enter the amount in {currency}.',
    bn: '{currency} মুদ্রায় পরিমাণটি লিখুন।',
  },
  pay_started: { en: 'Payment started', bn: 'পেমেন্ট শুরু হয়েছে' },
  pay_started_body: {
    en: 'Your payment has been created and is waiting for the money to arrive.',
    bn: 'আপনার পেমেন্ট তৈরি হয়েছে এবং অর্থ পৌঁছানোর অপেক্ষায় রয়েছে।',
  },
  pay_transaction_id: { en: 'Transaction ID', bn: 'লেনদেন আইডি' },
  pay_reference: { en: 'Reference', bn: 'রেফারেন্স' },
  pay_finish_body: {
    en: 'To finish, send the money with your chosen payment app and use the reference above exactly as shown. Once the payment SMS reaches the merchant, MiraclePay verifies it automatically. If the SMS does not match, you can add your payment details and proof below.',
    bn: 'সম্পন্ন করতে, আপনার পছন্দের পেমেন্ট অ্যাপ দিয়ে টাকা পাঠান এবং উপরের রেফারেন্সটি হুবহু ব্যবহার করুন। পেমেন্টের SMS বিক্রেতার কাছে পৌঁছালেই MiraclePay স্বয়ংক্রিয়ভাবে যাচাই করে নেবে। SMS না মিললে নিচে আপনার পেমেন্টের বিবরণ ও প্রমাণ যোগ করতে পারেন।',
  },
  pay_keep_note: {
    en: 'Keep your transaction ID and reference until the payment is confirmed.',
    bn: 'পেমেন্ট নিশ্চিত না হওয়া পর্যন্ত আপনার লেনদেন আইডি ও রেফারেন্স সংরক্ষণ করুন।',
  },
  pay_err_amount: {
    en: 'Please enter an amount greater than zero.',
    bn: 'অনুগ্রহ করে শূন্যের চেয়ে বড় একটি পরিমাণ লিখুন।',
  },
  pay_err_phone: {
    en: 'Please enter your phone number.',
    bn: 'অনুগ্রহ করে আপনার ফোন নম্বর লিখুন।',
  },
  pay_err_email: {
    en: 'Please enter your email address.',
    bn: 'অনুগ্রহ করে আপনার ইমেইল ঠিকানা লিখুন।',
  },
  pay_err_gateway: {
    en: 'Please choose how you want to pay.',
    bn: 'অনুগ্রহ করে পেমেন্টের মাধ্যম বেছে নিন।',
  },
  pay_err_start: {
    en: 'The payment could not be started. Please try again.',
    bn: 'পেমেন্ট শুরু করা যায়নি। অনুগ্রহ করে আবার চেষ্টা করুন।',
  },
  pay_err_load: {
    en: 'This payment link could not be loaded.',
    bn: 'এই পেমেন্ট লিংকটি লোড করা যায়নি।',
  },
  pay_err_no_link: {
    en: 'No payment link was specified in this URL.',
    bn: 'এই URL-এ কোনো পেমেন্ট লিংক দেওয়া হয়নি।',
  },
  // Hosted checkout
  co_loading: { en: 'Loading checkout…', bn: 'চেকআউট লোড হচ্ছে…' },
  step_review: { en: 'Review', bn: 'পর্যালোচনা' },
  step_pay: { en: 'Pay', bn: 'পেমেন্ট' },
  step_done: { en: 'Confirmed', bn: 'নিশ্চিত হয়েছে' },
  co_check_status: { en: 'Check status', bn: 'অবস্থা দেখুন' },
  co_reference: { en: 'Reference', bn: 'রেফারেন্স' },
  co_wallet_hint: { en: 'The mobile wallet number you sent the payment from.', bn: 'যে মোবাইল ওয়ালেট নম্বর থেকে পেমেন্ট পাঠিয়েছেন।' },
  co_trx_hint: { en: 'The transaction ID shown in your payment confirmation / SMS.', bn: 'আপনার পেমেন্ট কনফার্মেশন / SMS-এ দেখানো ট্রান্স্যাকশন আইডি।' },
  co_unavailable: { en: 'Checkout unavailable', bn: 'চেকআউট পাওয়া যাচ্ছে না' },
  co_pay: { en: 'Pay', bn: 'পেমেন্ট' },
  co_amount_due: { en: 'Amount due', bn: 'প্রদেয় পরিমাণ' },
  co_method: { en: 'Payment method', bn: 'পেমেন্টের মাধ্যম' },
  co_expires: { en: 'Expires', bn: 'মেয়াদ শেষ' },
  co_how_to_pay: { en: 'How to pay', bn: 'কীভাবে পেমেন্ট করবেন' },
  co_wallet_number: { en: 'Your wallet number', bn: 'আপনার ওয়ালেট নম্বর' },
  co_trx_id: { en: 'Transaction ID', bn: 'লেনদেন আইডি' },
  co_submitted: { en: 'Payment submitted', bn: 'পেমেন্ট জমা দেওয়া হয়েছে' },
  co_awaiting: { en: 'Awaiting confirmation', bn: 'নিশ্চিতকরণের অপেক্ষায়' },
  co_complete: { en: 'Payment complete', bn: 'পেমেন্ট সম্পন্ন' },
  co_complete_body: {
    en: 'Payment complete. Thank you — the merchant has been notified.',
    bn: 'পেমেন্ট সম্পন্ন হয়েছে। ধন্যবাদ — বিক্রেতাকে জানানো হয়েছে।',
  },
  co_status: { en: 'Payment status', bn: 'পেমেন্টের অবস্থা' },
  // Challenge Wave 4: previously hard-coded payer strings.
  co_submit_amount: {
    en: 'I have paid {amount} — submit details',
    bn: 'আমি {amount} পেমেন্ট করেছি — বিবরণ জমা দিন',
  },
  co_submitting: { en: 'Submitting…', bn: 'জমা দেওয়া হচ্ছে…' },
  co_err_sender: {
    en: 'Enter the wallet number you paid from (e.g. 01XXXXXXXXX).',
    bn: 'যে ওয়ালেট নম্বর থেকে পেমেন্ট পাঠিয়েছেন তা লিখুন (যেমন 01XXXXXXXXX)।',
  },
  co_err_trx: {
    en: 'Enter the transaction ID from your payment confirmation (6-20 letters/numbers).',
    bn: 'আপনার পেমেন্ট কনফার্মেশনের ট্রান্স্যাকশন আইডি লিখুন (৬-২০টি অক্ষর/সংখ্যা)।',
  },
  fx_hint: {
    en: '≈ {converted} (display only — you will be charged {charged})',
    bn: '≈ {converted} (শুধু দেখার জন্য — আপনার কাছ থেকে {charged} নেওয়া হবে)',
  },
  fx_display_currency: { en: 'Display currency', bn: 'প্রদর্শনের মুদ্রা' },
  pay_confirmed: {
    en: 'Payment confirmed — the merchant has been notified. Thank you!',
    bn: 'পেমেন্ট নিশ্চিত হয়েছে — বিক্রেতাকে জানানো হয়েছে। ধন্যবাদ!',
  },
  still_verifying: {
    en: 'You can close this page — the payment completes automatically when the confirmation SMS arrives; use Check status anytime.',
    bn: 'আপনি এই পেজটি বন্ধ করতে পারেন — কনফার্মেশন SMS এলেই পেমেন্ট স্বয়ংক্রিয়ভাবে সম্পন্ন হবে; যেকোনো সময় "অবস্থা দেখুন" ব্যবহার করুন।',
  },
  proof_heading: { en: 'Add payment proof', bn: 'পেমেন্টের প্রমাণ যোগ করুন' },
  proof_name: { en: 'Slip / screenshot name', bn: 'স্লিপ / স্ক্রিনশটের নাম' },
  proof_url: { en: 'Slip file link (https)', bn: 'স্লিপ ফাইলের লিংক (https)' },
  proof_submit: { en: 'Attach proof', bn: 'প্রমাণ সংযুক্ত করুন' },
  proof_done: {
    en: 'Proof attached — the merchant can see it on this payment.',
    bn: 'প্রমাণ সংযুক্ত হয়েছে — বিক্রেতা এই পেমেন্টে তা দেখতে পারবেন।',
  },
  proof_err: {
    en: 'Proof could not be attached. Check the file name and the https link, then try again.',
    bn: 'প্রমাণ সংযুক্ত করা যায়নি। ফাইলের নাম ও https লিংক যাচাই করে আবার চেষ্টা করুন।',
  },
  trust_heading: { en: 'Need help with this payment?', bn: 'এই পেমেন্টে সাহায্য দরকার?' },
  trust_wrong_number: {
    en: 'Paid the wrong number? Contact the merchant first with your transaction ID — if they cannot resolve it, email platform support and a dispute can be opened for the payment.',
    bn: 'ভুল নম্বরে পেমেন্ট করেছেন? প্রথমে আপনার ট্রান্স্যাকশন আইডিসহ বিক্রেতার সাথে যোগাযোগ করুন — তারা সমাধান করতে না পারলে প্ল্যাটফর্ম সাপোর্টে ইমেইল করুন; পেমেন্টটির জন্য বিরোধ খোলা যাবে।',
  },
  trust_support: { en: 'Platform support', bn: 'প্ল্যাটফর্ম সাপোর্ট' },
  trust_faq: { en: 'Read the FAQ', bn: 'FAQ পড়ুন' },
  // Payer leftovers externalised in Wave D1 (F11).
  gateway_fee: { en: 'Gateway fee', bn: 'গেটওয়ে ফি' },
  fee_value: { en: '{base} + {fee} fee', bn: '{base} + {fee} ফি' },
  copy: { en: 'Copy', bn: 'কপি করুন' },
  co_choose_how_you_paid: { en: 'Choose how you paid', bn: 'আপনি কীভাবে পেমেন্ট করেছেন তা বেছে নিন' },
  co_choose_asset: {
    en: 'Choose the asset you are paying with',
    bn: 'যে অ্যাসেট দিয়ে পেমেন্ট করছেন তা বেছে নিন',
  },
  trust_secure_checkout: {
    en: 'Secure hosted checkout by MiraclePay. Never share your wallet PIN — you only need the number you paid from and its transaction ID.',
    bn: 'MiraclePay-এর নিরাপদ হোস্টেড চেকআউট। কখনো আপনার ওয়ালেট PIN শেয়ার করবেন না — শুধু যে নম্বর থেকে পেমেন্ট করেছেন ও তার ট্রান্স্যাকশন আইডি দরকার।',
  },
  trust_secure_pay: {
    en: 'Secure payment by MiraclePay. Never share your wallet PIN.',
    bn: 'MiraclePay-এর নিরাপদ পেমেন্ট। কখনো আপনার ওয়ালেট PIN শেয়ার করবেন না।',
  },
  success_proof_heading: {
    en: 'Already sent the money? Add your details',
    bn: 'টাকা পাঠিয়ে দিয়েছেন? আপনার বিবরণ যোগ করুন',
  },
  success_proof_body: {
    en: 'If the confirmation SMS has not matched yet, enter the number you sent from and the transaction ID — no need to open the tracking page separately.',
    bn: 'কনফার্মেশন SMS এখনও না মিললে, যে নম্বর থেকে পাঠিয়েছেন ও ট্রান্স্যাকশন আইডি লিখুন — আলাদা করে ট্র্যাকিং পেজ খোলার দরকার নেই।',
  },
  success_proof_submit: { en: 'Submit payment details', bn: 'পেমেন্টের বিবরণ জমা দিন' },
  success_proof_done: {
    en: 'Details submitted — verification is under way.',
    bn: 'বিবরণ জমা দেওয়া হয়েছে — যাচাই চলছে।',
  },

  // Dashboard navigation (Wave 133).
  nav_overview: { en: 'Overview', bn: 'ওভারভিউ' },
  nav_transactions: { en: 'Transactions', bn: 'লেনদেন' },
  nav_disputes: { en: 'Disputes', bn: 'বিরোধ' },
  nav_payouts: { en: 'Payouts', bn: 'পে-আউট' },
  nav_customers: { en: 'Customers', bn: 'গ্রাহক' },
  nav_reports: { en: 'Reports', bn: 'রিপোর্ট' },
  nav_payment_links: { en: 'Payment Links', bn: 'পেমেন্ট লিংক' },
  nav_invoices: { en: 'Invoices', bn: 'ইনভয়েস' },
  nav_gateways: { en: 'Gateways', bn: 'গেটওয়ে' },
  nav_webhooks: { en: 'Webhooks', bn: 'ওয়েবহুক' },
  nav_api_keys: { en: 'API Keys', bn: 'API কী' },
  nav_settings: { en: 'Settings', bn: 'সেটিংস' },
  nav_notifications: { en: 'Notifications', bn: 'নোটিফিকেশন' },
  nav_team: { en: 'Team', bn: 'টিম' },
  nav_security: { en: 'Security', bn: 'নিরাপত্তা' },
  nav_admin: { en: 'Admin', bn: 'অ্যাডমিন' },

  nav_plugins: { en: 'Plugins', bn: 'প্লাগইন' },
  nav_connect_device: { en: 'Connect Device', bn: 'ডিভাইস সংযোগ' },
  nav_group_operate: { en: 'Operate', bn: 'পরিচালনা' },
  nav_group_configure: { en: 'Configure', bn: 'কনফিগার' },
  nav_group_admin: { en: 'Admin', bn: 'অ্যাডমিন' },
  nav_logout: { en: 'Log out', bn: 'লগ আউট' },
  nav_theme: { en: 'Theme', bn: 'থিম' },
  page_dashboard: { en: 'Dashboard', bn: 'ড্যাশবোর্ড' },
  page_transactions: { en: 'Transactions', bn: 'লেনদেন' },
  page_disputes: { en: 'Disputes', bn: 'বিরোধ' },
  page_payment_links: { en: 'Payment links', bn: 'পেমেন্ট লিংক' },
  page_invoices: { en: 'Invoices', bn: 'ইনভয়েস' },
  page_payouts: { en: 'Payouts', bn: 'পে-আউট' },
  page_customers: { en: 'Customers', bn: 'গ্রাহক' },
  page_reports: { en: 'Reports', bn: 'রিপোর্ট' },
  page_gateways: { en: 'Gateways', bn: 'গেটওয়ে' },
  page_webhooks: { en: 'Webhooks', bn: 'ওয়েবহুক' },
  page_api_keys: { en: 'API keys', bn: 'API কী' },
  page_plugins: { en: 'Plugins', bn: 'প্লাগইন' },
  page_settings: { en: 'Settings', bn: 'সেটিংস' },
  page_admin: { en: 'Admin panel', bn: 'অ্যাডমিন প্যানেল' },
  page_connect_device: { en: 'Connect Device', bn: 'ডিভাইস সংযোগ করুন' },
  card_recent_transactions: { en: 'Recent transactions', bn: 'সাম্প্রতিক লেনদেন' },
  card_create_payment: { en: 'Create payment', bn: 'পেমেন্ট তৈরি করুন' },
  card_search: { en: 'Search', bn: 'খুঁজুন' },
  card_branding: { en: 'Checkout branding', bn: 'চেকআউট ব্র্যান্ডিং' },
  card_notifications: { en: 'Notifications', bn: 'নোটিফিকেশন' },
  card_payouts: { en: 'Payouts', bn: 'পে-আউট' },
  card_security: { en: 'Security', bn: 'নিরাপত্তা' },
  card_custom_domain: { en: 'Custom domain', bn: 'কাস্টম ডোমেইন' },
  card_users: { en: 'Users', bn: 'ব্যবহারকারী' },
  card_merchants: { en: 'Merchants', bn: 'বিক্রেতা' },
  card_audit_log: { en: 'Audit log', bn: 'অডিট লগ' },
  card_platform_settings: { en: 'Platform settings', bn: 'প্ল্যাটফর্ম সেটিংস' },
  card_endpoints: { en: 'Endpoints', bn: 'এন্ডপয়েন্ট' },
  card_events: { en: 'Events', bn: 'ইভেন্ট' },
  card_deliveries: { en: 'Deliveries', bn: 'ডেলিভারি' },
  card_your_invoices: { en: 'Your invoices', bn: 'আপনার ইনভয়েস' },
  card_your_links: { en: 'Your payment links', bn: 'আপনার পেমেন্ট লিংক' },
  card_your_keys: { en: 'Your keys', bn: 'আপনার কী' },
  forgot_heading: { en: 'Reset your password', bn: 'পাসওয়ার্ড রিসেট করুন' },
  forgot_sub: { en: 'Enter your account email and we will send a reset token (valid for 1 hour).', bn: 'আপনার অ্যাকাউন্টের ইমেইল দিন, আমরা একটি রিসেট টোকেন পাঠাব (১ ঘণ্টা বৈধ)।' },
  forgot_send: { en: 'Send reset token', bn: 'রিসেট টোকেন পাঠান' },
  forgot_token: { en: 'Reset token', bn: 'রিসেট টোকেন' },
  forgot_new_password: { en: 'New password', bn: 'নতুন পাসওয়ার্ড' },
  forgot_hint: { en: 'At least 8 characters, with a number. Resetting ends all existing sessions.', bn: 'কমপক্ষে ৮ অক্ষর, একটি সংখ্যাসহ। রিসেট করলে সব বিদ্যমান সেশন শেষ হবে।' },
  forgot_set: { en: 'Set new password', bn: 'নতুন পাসওয়ার্ড সেট করুন' },
  forgot_back: { en: 'Back to sign in', bn: 'সাইন ইনে ফিরুন' },
  landing_foot_privacy: { en: 'Privacy', bn: 'গোপনীয়তা' },
  landing_foot_data_deletion: { en: 'Data deletion', bn: 'ডেটা মুছে ফেলা' },
  landing_foot_support_page: { en: 'Support page', bn: 'সাপোর্ট পেজ' },

  // Auth pages (Wave 133).
  auth_login_heading: { en: 'Log in to MiraclePay', bn: 'MiraclePay-তে লগ ইন করুন' },
  auth_register_heading: { en: 'Create your MiraclePay account', bn: 'আপনার MiraclePay অ্যাকাউন্ট তৈরি করুন' },
  auth_name: { en: 'Name', bn: 'নাম' },
  auth_email: { en: 'Email', bn: 'ইমেইল' },
  auth_password: { en: 'Password', bn: 'পাসওয়ার্ড' },
  auth_totp: { en: 'Two-factor code', bn: 'দ্বি-ধাপ কোড' },
  auth_login: { en: 'Log in', bn: 'লগ ইন' },
  auth_logging_in: { en: 'Logging in…', bn: 'লগ ইন হচ্ছে…' },
  auth_login_empty: {
    en: 'Please enter your email and password.',
    bn: 'অনুগ্রহ করে আপনার ইমেইল ও পাসওয়ার্ড লিখুন।',
  },
  auth_login_invalid: {
    en: 'That email or password is not correct. Please check both and try again.',
    bn: 'ইমেইল বা পাসওয়ার্ডটি সঠিক নয়। অনুগ্রহ করে দুটোই যাচাই করে আবার চেষ্টা করুন।',
  },
  auth_login_failed: {
    en: 'Login failed. Please check your connection and try again.',
    bn: 'লগ ইন ব্যর্থ হয়েছে। অনুগ্রহ করে সংযোগ যাচাই করে আবার চেষ্টা করুন।',
  },
  auth_register: { en: 'Create account', bn: 'অ্যাকাউন্ট তৈরি করুন' },

  // Landing page (v0.0.7 — full externalisation; English above is the
  // source text, these keys mirror every landing string).
  landing_nav_features: { en: 'Features', bn: 'ফিচার' },
  landing_nav_gateways: { en: 'Gateways', bn: 'গেটওয়ে' },
  landing_nav_pricing: { en: 'Pricing', bn: 'মূল্য' },
  landing_nav_faq: { en: 'FAQ', bn: 'সাধারণ প্রশ্ন' },
  landing_nav_login: { en: 'Login', bn: 'লগ ইন' },
  landing_get_started: { en: 'Get started', bn: 'শুরু করুন' },
  landing_get_started_free: { en: 'Get started free', bn: 'ফ্রি শুরু করুন' },
  landing_eyebrow: { en: 'Self-hosted · Open source', bn: 'সেলফ-হোস্টেড · ওপেন সোর্স' },
  landing_h1: { en: 'Payments that verify themselves', bn: 'পেমেন্ট যা নিজেই যাচাই হয়ে যায়' },
  landing_hero_sub: {
    en: 'Accept bKash, Nagad, Rocket, UPI, cards and more. Your customer pays with send-money — the confirmation SMS verifies the payment automatically. No screenshots, no phone calls, no manual matching.',
    bn: 'বিকাশ, নগদ, রকেট, UPI, কার্ডসহ আরও অনেক মাধ্যমে পেমেন্ট নিন। আপনার গ্রাহক সেন্ড-মানি করে পেমেন্ট করেন — কনফার্মেশন SMS-ই স্বয়ংক্রিয়ভাবে পেমেন্ট যাচাই করে দেয়। কোনো স্ক্রিনশট, ফোন কল বা ম্যানুয়াল মিলানোর ঝামেলা নেই।',
  },
  landing_see_how: { en: 'See how it works', bn: 'কীভাবে কাজ করে দেখুন' },
  landing_hero_note: {
    en: 'Free forever — ৳0 monthly, 0% per transaction. You run it on your own server.',
    bn: 'চিরকাল ফ্রি — মাসে ৳০, প্রতি লেনদেনে 0%। আপনি নিজের সার্ভারেই চালান।',
  },
  landing_vc_title: { en: 'Merchant dashboard', bn: 'বিক্রেতার ড্যাশবোর্ড' },
  landing_vc_live: { en: 'Live', bn: 'লাইভ' },
  landing_vc_today: { en: 'Today', bn: 'আজ' },
  landing_vc_verified: { en: 'Verified', bn: 'যাচাইকৃত' },
  landing_vc_pending: { en: 'Pending', bn: 'অপেক্ষমাণ' },
  landing_vc_review: { en: 'Review', bn: 'পর্যালোচনা' },
  landing_vc_payment: { en: 'Payment', bn: 'পেমেন্ট' },
  landing_vc_sms_row: {
    en: 'bKash send-money received · ৳1,250 · TrxID 9HX…',
    bn: 'বিকাশ সেন্ড-মানি পৌঁছেছে · ৳১,২৫০ · TrxID 9HX…',
  },
  landing_vc_matched: { en: 'Matched to payment #1042 —', bn: 'পেমেন্ট #1042-এর সাথে মিলেছে —' },
  landing_vc_verified_sms: { en: 'Verified by SMS', bn: 'SMS দিয়ে যাচাইকৃত' },
  landing_stat_gateways: { en: 'Gateways built in', bn: 'বিল্ট-ইন গেটওয়ে' },
  landing_stat_regions: { en: 'Gateway groups, one checkout', bn: 'গেটওয়ে গ্রুপ, একটাই চেকআউট' },
  landing_stat_cut: { en: 'Per-transaction cut', bn: 'প্রতি লেনদেনে কাট' },
  landing_stat_hosted: { en: 'Self-hosted, your data', bn: 'সেলফ-হোস্টেড, আপনার ডেটা' },
  landing_gw_heading: { en: 'One checkout, every wallet', bn: 'একটাই চেকআউট, সব ওয়ালেট' },
  landing_gw_sub: {
    en: 'Mobile banking, wallets, UPI, and cards — grouped by region, enabled per merchant.',
    bn: 'মোবাইল ব্যাংকিং, ওয়ালেট, UPI আর কার্ড — অঞ্চল অনুযায়ী সাজানো, প্রতিটি বিক্রেতার জন্য আলাদাভাবে চালু করা যায়।',
  },
  landing_region_bangladesh: { en: 'Bangladesh', bn: 'বাংলাদেশ' },
  landing_region_india: { en: 'India', bn: 'ভারত' },
  landing_region_pakistan: { en: 'Pakistan', bn: 'পাকিস্তান' },
  landing_region_global: { en: 'Global & crypto', bn: 'গ্লোবাল ও ক্রিপ্টো' },
  landing_region_banks: { en: 'Banks & aggregators', bn: 'ব্যাংক ও অ্যাগ্রিগেটর' },
  landing_region_manual: { en: 'Bank & manual', bn: 'ব্যাংক ও ম্যানুয়াল' },
  landing_feat_heading: { en: 'Everything between “pay” and “paid”', bn: '“পে” থেকে “পেইড” পর্যন্ত সবকিছু' },
  landing_feat_sub: {
    en: 'Accept, verify, and reconcile payments — without handing your payment flow to a third party.',
    bn: 'পেমেন্ট গ্রহণ, যাচাই আর মিলান — আপনার পেমেন্ট প্রবাহ কোনো তৃতীয় পক্ষের হাতে না দিয়েই।',
  },
  landing_feat_hosted_title: { en: 'Hosted checkout', bn: 'হোস্টেড চেকআউট' },
  landing_feat_hosted_desc: {
    en: 'A ready-made, mobile-first checkout page for every payment. Share it, redirect to it, or embed it — no PCI scope and no custom payment page to build or maintain.',
    bn: 'প্রতিটি পেমেন্টের জন্য তৈরি, মোবাইল-প্রথম চেকআউট পেজ। শেয়ার করুন, রিডাইরেক্ট করুন বা এমবেড করুন — কোনো PCI স্কোপ নেই, আলাদা পেমেন্ট পেজ বানানো বা রক্ষণাবেক্ষণের ঝামেলাও নেই।',
  },
  landing_feat_links_title: { en: 'Payment links', bn: 'পেমেন্ট লিংক' },
  landing_feat_links_desc: {
    en: 'Create a link for any amount and share it anywhere — Messenger, WhatsApp, SMS, or social media. Customers open the link, pay, and you get notified.',
    bn: 'যেকোনো পরিমাণের জন্য লিংক বানিয়ে যেকোনো জায়গায় শেয়ার করুন — Messenger, WhatsApp, SMS বা সোশ্যাল মিডিয়া। গ্রাহক লিংক খুলে পেমেন্ট করেন, আর আপনি নোটিফিকেশন পান।',
  },
  landing_feat_invoices_title: { en: 'Invoices', bn: 'ইনভয়েস' },
  landing_feat_invoices_desc: {
    en: 'Issue clean, trackable invoices with a built-in pay button. See at a glance what is unpaid, paid, or overdue, and let customers settle in one tap.',
    bn: 'বিল্ট-ইন পে বোতামসহ পরিষ্কার, ট্র্যাকযোগ্য ইনভয়েস পাঠান। কোনটা বাকি, কোনটা পরিশোধিত, কোনটা মেয়াদোত্তীর্ণ — এক নজরেই দেখুন, আর গ্রাহক এক ট্যাপেই পরিশোধ করুন।',
  },
  landing_feat_sms_title: { en: 'SMS verification engine', bn: 'SMS যাচাই ইঞ্জিন' },
  landing_feat_sms_desc: {
    en: 'Incoming payment SMS messages are parsed and matched against pending payments automatically, so a send-money payment is confirmed without manual screenshots or phone calls.',
    bn: 'আসা পেমেন্ট SMS স্বয়ংক্রিয়ভাবে পড়ে অপেক্ষমাণ পেমেন্টের সাথে মিলিয়ে দেওয়া হয়, তাই সেন্ড-মানি পেমেন্ট নিশ্চিত হয় ম্যানুয়াল স্ক্রিনশট বা ফোন কল ছাড়াই।',
  },
  landing_feat_webhooks_title: { en: 'Webhooks with HMAC signatures', bn: 'HMAC স্বাক্ষরসহ ওয়েবহুক' },
  landing_feat_webhooks_desc: {
    en: 'Get a signed server-to-server callback the moment a payment is verified. Every webhook carries an HMAC signature so you can prove it really came from MiraclePay.',
    bn: 'পেমেন্ট যাচাই হওয়ার মুহূর্তেই স্বাক্ষরিত সার্ভার-টু-সার্ভার কলব্যাক পান। প্রতিটি ওয়েবহুকে HMAC স্বাক্ষর থাকে, তাই প্রমাণ করতে পারবেন এটি সত্যিই MiraclePay থেকেই এসেছে।',
  },
  landing_feat_api_title: { en: 'REST API, JS SDK + API keys', bn: 'REST API, JS SDK + API কী' },
  landing_feat_api_desc: {
    en: 'Create and check payments from any stack over a simple REST API (166 OpenAPI-documented operations) or with the zero-dependency JavaScript SDK (@miraclepay/sdk), authenticated with scoped API keys you can issue, rotate, and revoke from the dashboard.',
    bn: 'সহজ REST API (166টি OpenAPI-নথিভুক্ত অপারেশন) অথবা শূন্য-ডিপেন্ডেন্সি JavaScript SDK (@miraclepay/sdk) দিয়ে যেকোনো স্ট্যাক থেকে পেমেন্ট তৈরি ও যাচাই করুন — ড্যাশবোর্ড থেকে ইস্যু, রোটেট ও বাতিল করা যায় এমন স্কোপড API কী দিয়ে প্রমাণীকরণ।',
  },
  landing_feat_plugins_title: { en: 'Plugins', bn: 'প্লাগইন' },
  landing_feat_plugins_desc: {
    en: 'Extend MiraclePay with plugins: confined psychoscript plugins run in-process for gateways, SMS parsers, and transformers, and an HTTP lane lets external services plug in too — without giving plugin code free rein over your server.',
    bn: 'প্লাগইন দিয়ে MiraclePay বাড়ান: সীমাবদ্ধ psychoscript প্লাগইন ইন-প্রসেসে চলে গেটওয়ে, SMS পার্সার আর ট্রান্সফরমারের জন্য, আর HTTP লেন দিয়ে বাইরের সার্ভিসও যুক্ত হতে পারে — প্লাগইন কোডকে আপনার সার্ভারে অবাধ ক্ষমতা না দিয়েই।',
  },
  landing_feat_android_title: { en: 'Android companion app', bn: 'Android সঙ্গী অ্যাপ' },
  landing_feat_android_desc: {
    en: 'The free Android app sits on the phone that receives your wallet SMS, forwards each confirmation securely to your own server, and keeps working offline with a retry queue — in English and Bangla.',
    bn: 'ফ্রি Android অ্যাপটি থাকে যে ফোনে আপনার ওয়ালেট SMS আসে, প্রতিটি কনফার্মেশন নিরাপদে আপনার নিজের সার্ভারে পাঠায়, আর অফলাইনেও রিট্রাই কিউ দিয়ে কাজ চালিয়ে যায় — ইংরেজি ও বাংলায়।',
  },
  landing_feat_settlements_title: { en: 'Settlements', bn: 'সেটেলমেন্ট' },
  landing_feat_settlements_desc: {
    en: 'Track verified payments, balances, and payouts per gateway and per currency, with a clear record of what has been settled and what is still pending.',
    bn: 'গেটওয়ে ও মুদ্রা অনুযায়ী যাচাইকৃত পেমেন্ট, ব্যালেন্স আর পে-আউট ট্র্যাক করুন — কোনটা সেটেল হয়েছে আর কোনটা অপেক্ষমাণ, তার পরিষ্কার রেকর্ডসহ।',
  },
  landing_feat_shield_title: { en: 'Self-hosted AGPL', bn: 'সেলফ-হোস্টেড AGPL' },
  landing_feat_shield_desc: {
    en: 'Run MiraclePay on your own server, under your own control. Your payment data, SMS data, and keys stay on infrastructure you own — no middleman holding your money flow.',
    bn: 'আপনার নিজের সার্ভারে, নিজের নিয়ন্ত্রণে MiraclePay চালান। আপনার পেমেন্ট ডেটা, SMS ডেটা আর কী থাকে আপনার নিজের অবকাঠামোতেই — আপনার অর্থপ্রবাহের উপর কোনো মধ্যস্থতাকারীর হাত নেই।',
  },
  landing_how_heading: { en: 'How it works', bn: 'কীভাবে কাজ করে' },
  landing_step_create_title: { en: 'Create a payment', bn: 'একটি পেমেন্ট তৈরি করুন' },
  landing_step_create_desc: {
    en: 'Create a payment from the dashboard, a payment link, an invoice, or the REST API. MiraclePay shows the customer exactly where and how much to pay.',
    bn: 'ড্যাশবোর্ড, পেমেন্ট লিংক, ইনভয়েস অথবা REST API থেকে পেমেন্ট তৈরি করুন। MiraclePay গ্রাহককে ঠিকঠাক দেখিয়ে দেয় কোথায় আর কত টাকা পাঠাতে হবে।',
  },
  landing_step_pays_title: { en: 'Customer pays with send-money', bn: 'গ্রাহক সেন্ড-মানি করে পেমেন্ট করেন' },
  landing_step_pays_desc: {
    en: 'The customer pays with send-money from their own mobile banking app — bKash, Nagad, Rocket, and more — using the number and amount on the checkout page.',
    bn: 'গ্রাহক নিজের মোবাইল ব্যাংকিং অ্যাপ থেকে সেন্ড-মানি করে পেমেন্ট করেন — বিকাশ, নগদ, রকেটসহ আরও অনেক — চেকআউট পেজে দেওয়া নম্বর ও পরিমাণ ব্যবহার করে।',
  },
  landing_step_sms_title: { en: 'SMS verifies it automatically', bn: 'SMS স্বয়ংক্রিয়ভাবে যাচাই করে' },
  landing_step_sms_desc: {
    en: 'The confirmation SMS is matched to the pending payment, the payment is marked paid, and a signed webhook fires to your system.',
    bn: 'কনফার্মেশন SMS অপেক্ষমাণ পেমেন্টের সাথে মিলিয়ে দেওয়া হয়, পেমেন্টটি পরিশোধিত হিসেবে চিহ্নিত হয়, আর আপনার সিস্টেমে একটি স্বাক্ষরিত ওয়েবহুক যায়।',
  },
  landing_price_heading: { en: 'Pricing', bn: 'মূল্য' },
  landing_price_per: { en: '/ forever · 0% per transaction', bn: '/ চিরকালের জন্য · প্রতি লেনদেনে 0%' },
  landing_price_body: {
    en: 'MiraclePay is self-hosted, free, AGPL-3.0 software. Download it, run it on your own server, and keep it forever — no monthly fee, no per-transaction cut, and no licence cost. You only pay your own hosting and whatever your payment gateways charge you directly.',
    bn: 'MiraclePay সেলফ-হোস্টেড, ফ্রি, AGPL-3.0 সফটওয়্যার। ডাউনলোড করুন, নিজের সার্ভারে চালান, চিরকাল রেখে দিন — কোনো মাসিক ফি নেই, প্রতি লেনদেনে কাট নেই, লাইসেন্স খরচও নেই। আপনি শুধু নিজের হোস্টিংয়ের খরচ দেন আর আপনার পেমেন্ট গেটওয়েগুলো সরাসরি যা চার্জ করে তাই।',
  },
  landing_faq_heading: { en: 'Frequently asked questions', bn: 'সাধারণ প্রশ্নোত্তর' },
  landing_faq_sub: {
    en: 'Straight answers about custody, cost, licensing, and where your data lives.',
    bn: 'হেফাজত, খরচ, লাইসেন্সিং আর আপনার ডেটা কোথায় থাকে — সোজাসাপ্টা উত্তর।',
  },
  landing_faq_custody_q: { en: 'Do you hold my money?', bn: 'আপনারা কি আমার টাকা ধরে রাখেন?' },
  landing_faq_custody_a: {
    en: 'No. MiraclePay is self-hosted software, not a wallet or an aggregator. With send-money, your customer pays directly into your own wallet account, and MiraclePay only reads the confirmation SMS to verify the payment. MiraclePay never custodies, routes, or touches your funds.',
    bn: 'না। MiraclePay সেলফ-হোস্টেড সফটওয়্যার, কোনো ওয়ালেট বা অ্যাগ্রিগেটর নয়। সেন্ড-মানিতে আপনার গ্রাহক সরাসরি আপনার নিজের ওয়ালেট অ্যাকাউন্টে টাকা পাঠান, আর MiraclePay শুধু কনফার্মেশন SMS পড়ে পেমেন্ট যাচাই করে। MiraclePay কখনো আপনার অর্থ হেফাজত, রুট বা স্পর্শ করে না।',
  },
  landing_faq_free_q: { en: 'Is it really free?', bn: 'এটা কি সত্যিই ফ্রি?' },
  landing_faq_free_a: {
    en: 'Yes. MiraclePay is AGPL-3.0 open-source software: ৳0 to download and run, and 0% per transaction — we take no cut. You pay for your own hosting, and your payment gateways may charge you their own fees directly; those are between you and the gateway.',
    bn: 'হ্যাঁ। MiraclePay AGPL-3.0 ওপেন-সোর্স সফটওয়্যার: ডাউনলোড ও চালাতে ৳০, আর প্রতি লেনদেনে 0% — আমরা কোনো কাট নিই না। আপনি নিজের হোস্টিংয়ের খরচ দেন, আর আপনার পেমেন্ট গেটওয়েগুলো সরাসরি নিজেদের ফি নিতে পারে; সেটা আপনার ও গেটওয়ের মধ্যকার বিষয়।',
  },
  landing_faq_sms_q: { en: 'How does SMS verification work — do I need the Android app?', bn: 'SMS যাচাই কীভাবে কাজ করে — Android অ্যাপ কি লাগবেই?' },
  landing_faq_sms_a: {
    en: 'For send-money gateways (bKash, Nagad, Rocket and similar), yes: install the free MiraclePay Android app on the phone that receives the wallet\'s confirmation SMS. The app forwards each SMS to your server, where the verification engine matches amount, sender, and transaction ID against the pending payment. Gateways with their own online APIs (for example Stripe or PayPal) verify without the app.',
    bn: 'সেন্ড-মানি গেটওয়ের (বিকাশ, নগদ, রকেট ও অনুরূপ) জন্য হ্যাঁ: যে ফোনে ওয়ালেটের কনফার্মেশন SMS আসে, সেখানে ফ্রি MiraclePay Android অ্যাপ ইনস্টল করুন। অ্যাপটি প্রতিটি SMS আপনার সার্ভারে পাঠায়, যেখানে যাচাই ইঞ্জিন পরিমাণ, প্রেরক আর ট্রান্স্যাকশন আইডি অপেক্ষমাণ পেমেন্টের সাথে মেলায়। যেসব গেটওয়ের নিজস্ব অনলাইন API আছে (যেমন Stripe বা PayPal), সেগুলো অ্যাপ ছাড়াই যাচাই হয়।',
  },
  landing_faq_agpl_q: { en: 'What does AGPL-3.0 require of me?', bn: 'AGPL-3.0 আমার কাছে কী চায়?' },
  landing_faq_agpl_a: {
    en: 'In plain English: you may use, modify, and run MiraclePay freely, including commercially. If you distribute it, or run a modified version as a network service that others use, you must offer those users the corresponding source code under the same AGPL-3.0 licence. This is a summary, not legal advice — read the LICENSE file for the full terms.',
    bn: 'সহজ ভাষায়: আপনি MiraclePay অবাধে ব্যবহার, পরিবর্তন ও চালাতে পারেন, বাণিজ্যিকভাবেও। আপনি এটি বিতরণ করলে, অথবা পরিবর্তিত সংস্করণ নেটওয়ার্ক সার্ভিস হিসেবে চালালে যেটা অন্যরা ব্যবহার করে, সেই ব্যবহারকারীদের একই AGPL-3.0 লাইসেন্সে সংশ্লিষ্ট সোর্স কোড দিতে হবে। এটি সারসংক্ষেপ, আইনি পরামর্শ নয় — পূর্ণ শর্তের জন্য LICENSE ফাইল পড়ুন।',
  },
  landing_faq_data_q: { en: 'Where does my data live?', bn: 'আমার ডেটা কোথায় থাকে?' },
  landing_faq_data_a: {
    en: 'On your server. MiraclePay runs on infrastructure you control, and your payment and customer data stays in your own database. SMS content is sent only from your Android phone to your own MiraclePay instance — it is never sent to us or to any third party by the software.',
    bn: 'আপনার সার্ভারে। MiraclePay চলে আপনার নিয়ন্ত্রিত অবকাঠামোতে, আর আপনার পেমেন্ট ও গ্রাহকের ডেটা থাকে আপনার নিজের ডেটাবেসে। SMS-এর বিষয়বস্তু যায় শুধু আপনার Android ফোন থেকে আপনার নিজের MiraclePay ইনস্ট্যান্সে — সফটওয়্যারটি তা আমাদের কাছে বা কোনো তৃতীয় পক্ষের কাছে কখনো পাঠায় না।',
  },
  landing_faq_fails_q: { en: 'What if verification fails?', bn: 'যাচাই ব্যর্থ হলে কী হয়?' },
  landing_faq_fails_a: {
    en: 'Nothing is silently lost. Payments that cannot be matched automatically are flagged for manual review in the dashboard, where you can check the SMS evidence and approve or reject them. If a customer paid the wrong amount or to the wrong number, the dispute flow gives you a recorded path to resolve it with the customer.',
    bn: 'কিছুই নীরবে হারায় না। যেসব পেমেন্ট স্বয়ংক্রিয়ভাবে মেলানো যায় না, সেগুলো ড্যাশবোর্ডে ম্যানুয়াল পর্যালোচনার জন্য চিহ্নিত হয়, যেখানে আপনি SMS প্রমাণ দেখে অনুমোদন বা প্রত্যাখ্যান করতে পারেন। গ্রাহক ভুল পরিমাণে বা ভুল নম্বরে পেমেন্ট করলে, বিরোধ প্রবাহ আপনাকে গ্রাহকের সাথে সমাধানের একটি নথিভুক্ত পথ দেয়।',
  },
  landing_faq_licensed_q: { en: 'Is this a licensed payment service?', bn: 'এটি কি লাইসেন্সপ্রাপ্ত পেমেন্ট সার্ভিস?' },
  landing_faq_licensed_a: {
    en: 'No — and it does not claim to be. MiraclePay is self-hosted software, not a licensed payment service or aggregator. You accept payments through your own wallet and gateway accounts, under those providers\' terms; MiraclePay is the automation layer on top.',
    bn: 'না — আর এটি তেমন দাবিও করে না। MiraclePay সেলফ-হোস্টেড সফটওয়্যার, লাইসেন্সপ্রাপ্ত পেমেন্ট সার্ভিস বা অ্যাগ্রিগেটর নয়। আপনি পেমেন্ট গ্রহণ করেন আপনার নিজের ওয়ালেট ও গেটওয়ে অ্যাকাউন্ট দিয়ে, সেই প্রদানকারীদের শর্ত অনুযায়ী; MiraclePay তার উপরের অটোমেশন স্তর।',
  },
  landing_faq_help_q: { en: 'Where do I get help?', bn: 'সাহায্য কোথায় পাব?' },
  landing_faq_help_a: {
    en: 'Open an issue on the GitHub repository — that is the support channel — and check the documentation in the repo (install, operations, API and webhook guides) first; most setup questions are answered there.',
    bn: 'GitHub রিপোজিটরিতে একটি issue খুলুন — এটাই সাপোর্ট চ্যানেল — আর আগে রিপোর ডকুমেন্টেশন (ইনস্টল, অপারেশন, API ও ওয়েবহুক গাইড) দেখে নিন; বেশিরভাগ সেটআপ প্রশ্নের উত্তর সেখানেই আছে।',
  },
  landing_illustration: {
    en: 'Illustration — example dashboard with sample figures, not real payment data.',
    bn: 'চিত্রণ — নমুনা সংখ্যাসহ উদাহরণ ড্যাশবোর্ড, আসল পেমেন্টের তথ্য নয়।',
  },
  landing_badge_source: { en: 'GitHub — source code', bn: 'GitHub — সোর্স কোড' },
  landing_badge_release: { en: 'Latest release — v0.0.10', bn: 'সর্বশেষ রিলিজ — v0.0.10' },
  landing_badge_ci: { en: 'CI — GitHub Actions', bn: 'CI — GitHub Actions' },
  landing_badge_licence: { en: 'Licence — AGPL-3.0', bn: 'লাইসেন্স — AGPL-3.0' },
  landing_open_heading: { en: 'Built in the open', bn: 'খোলামেলাভাবে তৈরি' },
  landing_open_sub: {
    en: 'No testimonials and no invented numbers — the proof is the public repository: every release, CI run, and test is there to check.',
    bn: 'কোনো প্রশংসাপত্র বা বানানো সংখ্যা নয় — প্রমাণ হলো পাবলিক রিপোজিটরি: প্রতিটি রিলিজ, CI রান আর টেস্ট সেখানে যাচাই করার জন্য আছে।',
  },
  landing_open_line: {
    en: '980+ Rust tests plus JS and PHP SDK tests, run in CI on every push · AGPL-3.0 · Developed in public on GitHub.',
    bn: '980+ Rust টেস্ট, সঙ্গে JS ও PHP SDK টেস্ট — প্রতিটি push-এ CI-তে চলে · AGPL-3.0 · GitHub-এ প্রকাশ্যে তৈরি।',
  },
  landing_foot_api_docs: { en: 'API docs', bn: 'API ডকস' },
  landing_foot_docs: { en: 'Docs', bn: 'ডকস' },
  landing_foot_changelog: { en: 'Changelog', bn: 'পরিবর্তনের তালিকা' },
  landing_foot_license: { en: 'License', bn: 'লাইসেন্স' },
  landing_foot_support: { en: 'Support', bn: 'সাপোর্ট' },
  landing_foot_selfhosted: { en: 'Self-hosted, free, AGPL-3.0', bn: 'সেলফ-হোস্টেড, ফ্রি, AGPL-3.0' },
  landing_foot_disclaimer: {
    en: 'MiraclePay is an independent open-source project — not affiliated with miraclepay.com or any other company using a similar name.',
    bn: 'MiraclePay একটি স্বাধীন ওপেন-সোর্স প্রকল্প — miraclepay.com বা একই ধরনের নাম ব্যবহারকারী অন্য কোনো কোম্পানির সাথে সংশ্লিষ্ট নয়।',
  },
};

const STORAGE_KEY = 'mp-lang';

export function getLang(): Lang {
  try {
    return window.localStorage.getItem(STORAGE_KEY) === 'bn' ? 'bn' : 'en';
  } catch {
    return 'en';
  }
}

export function setLang(lang: Lang): void {
  try {
    window.localStorage.setItem(STORAGE_KEY, lang);
  } catch {
    // Storage unavailable (private mode): language applies to this
    // page view only.
  }
  applyI18n(lang);
}

/** Translate `key` in `lang` (default: stored choice), substituting
 * `{name}` placeholders from `params`. Unknown keys fall back to
 * the key itself so a missing string is visible, never silent. */
export function t(key: string, params: Record<string, string> = {}, lang: Lang = getLang()): string {
  const entry = STRINGS[key];
  if (!entry) return key;
  let text = entry[lang] ?? entry.en;
  for (const [name, value] of Object.entries(params)) {
    text = text.replaceAll(`{${name}}`, value);
  }
  return text;
}

/** Apply `lang` to every `[data-i18n]` element on the page and sync
 * the document language. Returns the applied language. */
export function applyI18n(lang: Lang = getLang()): Lang {
  document.documentElement.lang = lang === 'bn' ? 'bn' : 'en';
  document.querySelectorAll<HTMLElement>('[data-i18n]').forEach((el) => {
    const key = el.dataset.i18n;
    if (key) el.textContent = t(key, {}, lang);
  });
  return lang;
}

/** The other language, for the toggle button label/behaviour. */
export function otherLang(lang: Lang): Lang {
  return lang === 'bn' ? 'en' : 'bn';
}

/** Label shown on the toggle: the language you switch TO. */
export function toggleLabel(lang: Lang): string {
  return lang === 'bn' ? 'English' : 'বাংলা';
}
