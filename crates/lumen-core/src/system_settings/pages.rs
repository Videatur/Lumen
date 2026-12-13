//! Settings page → `ms-settings:` URI.
//!
//! The index of the Settings app names pages (`SettingsPageClipboard`) but
//! not the URI that opens them. This table was generated once from the
//! page/URI string pairs in `SystemSettings.dll` (Windows 11 build 26300,
//! 150 pairs), checked against the Microsoft Learn list of `ms-settings:`
//! URIs, and completed by hand for 13 pages the DLL pairs with no URI
//! (marked *manual*). Pages ending in a digit (`SettingsPageStart2`, a newer
//! variant) fall back to the page without it (see [`super::page_uri`]).

/// Sorted by page id, for binary search.
pub(super) const PAGES: [(&str, &str); 163] = [
    ("SettingsPageA9", "ms-settings:a9"),
    ("SettingsPageAIComponents", "ms-settings:aicomponents"),
    ("SettingsPageAbout", "ms-settings:about"),
    (
        "SettingsPageAccountsEmailApp",
        "ms-settings:emailandaccounts",
    ),
    ("SettingsPageAccountsPicture", "ms-settings:yourinfo"),
    ("SettingsPageAccountsSync", "ms-settings:backup"),
    ("SettingsPageAccountsUsers", "ms-settings:otherusers"), // manual
    ("SettingsPageActivate", "ms-settings:activation"),
    ("SettingsPageAdvancedApps", "ms-settings:advanced-apps"),
    ("SettingsPageAdvancedSystemSettings", "ms-settings:about"), // manual
    ("SettingsPageAppActions", "ms-settings:appactions"),
    (
        "SettingsPageAppBrowserProtection",
        "ms-settings:apps-appbrowserprotection",
    ),
    ("SettingsPageAppUpdates", "ms-settings:appupdate"),
    ("SettingsPageAppsDefaults", "ms-settings:defaultapps"),
    ("SettingsPageAppsForWebsites", "ms-settings:appsforwebsites"),
    ("SettingsPageAppsNotifications", "ms-settings:notifications"),
    ("SettingsPageAudio", "ms-settings:apps-volume"),
    (
        "SettingsPageBackground",
        "ms-settings:personalization-background",
    ),
    ("SettingsPageC2D", "ms-settings:clicktodo"),
    ("SettingsPageClipboard", "ms-settings:clipboard"),
    ("SettingsPageCloudPC", "ms-settings:privacy-cloudpc"),
    ("SettingsPageColors", "ms-settings:colors"),
    ("SettingsPageContinuum", "ms-settings:project"),
    (
        "SettingsPageDeviceEncryption",
        "ms-settings:deviceencryption",
    ),
    ("SettingsPageDevices", "ms-settings:bluetooth"),
    ("SettingsPageDevicesCameras", "ms-settings:camera"),
    (
        "SettingsPageDevicesDL",
        "ms-settings:personalization-lighting",
    ),
    (
        "SettingsPageDevicesKeyboard",
        "ms-settings:devices-keyboard",
    ),
    (
        "SettingsPageDevicesMobileDevices",
        "ms-settings:mobile-devices",
    ),
    ("SettingsPageDevicesPen", "ms-settings:pen"),
    ("SettingsPageDevicesPrinters", "ms-settings:printers"),
    ("SettingsPageDevicesTouch", "ms-settings:devices-touch"),
    (
        "SettingsPageDevicesTouchpad",
        "ms-settings:devices-touchpad",
    ),
    (
        "SettingsPageEaseOfAccessAudio",
        "ms-settings:easeofaccess-audio",
    ),
    (
        "SettingsPageEaseOfAccessClosedCaptioning",
        "ms-settings:easeofaccess-closedcaptioning",
    ),
    (
        "SettingsPageEaseOfAccessColorFilter",
        "ms-settings:easeofaccess-colorfilter",
    ),
    (
        "SettingsPageEaseOfAccessEyeGaze",
        "ms-settings:easeofaccess-eyecontrol",
    ),
    (
        "SettingsPageEaseOfAccessHearingAids",
        "ms-settings:easeofaccess-hearingaids",
    ),
    (
        "SettingsPageEaseOfAccessHighContrast",
        "ms-settings:easeofaccess-highcontrast",
    ),
    (
        "SettingsPageEaseOfAccessKeyboard",
        "ms-settings:easeofaccess-keyboard",
    ),
    (
        "SettingsPageEaseOfAccessMagnifier",
        "ms-settings:easeofaccess-magnifier",
    ),
    (
        "SettingsPageEaseOfAccessMouse",
        "ms-settings:easeofaccess-mouse",
    ),
    (
        "SettingsPageEaseOfAccessMousePointer",
        "ms-settings:easeofaccess-mousepointer",
    ),
    (
        "SettingsPageEaseOfAccessNarrator",
        "ms-settings:easeofaccess-narrator",
    ),
    (
        "SettingsPageEaseOfAccessNarratorNS",
        "ms-settings:easeofaccess-narrator",
    ), // manual
    (
        "SettingsPageEaseOfAccessReadingAssist",
        "ms-settings:easeofaccess-readingassist",
    ),
    (
        "SettingsPageEaseOfAccessScreenTint",
        "ms-settings:easeofaccess-screentint",
    ),
    (
        "SettingsPageEaseOfAccessSpeechRecognition",
        "ms-settings:easeofaccess-speechrecognition",
    ),
    (
        "SettingsPageEaseOfAccessTextCursor",
        "ms-settings:easeofaccess-cursor",
    ),
    (
        "SettingsPageEaseOfAccessTextSize",
        "ms-settings:easeofaccess-display",
    ),
    (
        "SettingsPageEaseOfAccessVisualEffects",
        "ms-settings:easeofaccess-visualeffects",
    ),
    ("SettingsPageExtensibility", "ms-settings:extras"),
    ("SettingsPageFindMyDevice", "ms-settings:findmydevice"),
    ("SettingsPageFlights", "ms-settings:windowsinsider"), // manual
    ("SettingsPageFocus", "ms-settings:quiethours"),
    ("SettingsPageFonts", "ms-settings:fonts"),
    ("SettingsPageGameBar", "ms-settings:gaming-gamebar"),
    ("SettingsPageGameDVR", "ms-settings:gaming-gamedvr"),
    ("SettingsPageGameMode", "ms-settings:gaming-gamemode"),
    ("SettingsPageGamingPosture", "ms-settings:gaming-fullscreen"),
    (
        "SettingsPageGroupAccounts",
        "ms-settings:dateandtime-showClockInNotificationCenter",
    ),
    ("SettingsPageGroupNetwork", "ms-settings:system"),
    ("SettingsPageGroupPrivacy", "ms-settings:security"),
    ("SettingsPageGroupSecurity", "ms-settings:personalization"),
    ("SettingsPageInstalledApps", "ms-settings:appsfeatures"),
    ("SettingsPageLockScreen", "ms-settings:lockscreen"),
    ("SettingsPageLockScreenOld", "ms-settings:lockscreen"), // manual
    ("SettingsPageMaps", "ms-settings:maps"),
    ("SettingsPageMultiTasking", "ms-settings:multitasking"),
    (
        "SettingsPageNetworkAirplaneMode",
        "ms-settings:network-airplanemode",
    ),
    ("SettingsPageNetworkDialup", "ms-settings:network-dialup"),
    (
        "SettingsPageNetworkDirectAccess",
        "ms-settings:network-directaccess",
    ),
    (
        "SettingsPageNetworkEthernet",
        "ms-settings:network-ethernet",
    ),
    (
        "SettingsPageNetworkManageAdapterOptions",
        "ms-settings:network-advancedsettings",
    ),
    (
        "SettingsPageNetworkMobileBroadband",
        "ms-settings:network-cellular",
    ),
    (
        "SettingsPageNetworkMobileHotspot",
        "ms-settings:network-mobilehotspot",
    ),
    ("SettingsPageNetworkProxy", "ms-settings:network-proxy"),
    ("SettingsPageNetworkVPN", "ms-settings:network-vpn"),
    ("SettingsPageNetworkWiFi", "ms-settings:network-wifi"),
    ("SettingsPageNetworkWorkplace", "ms-settings:workplace"), // manual
    (
        "SettingsPageOptionalFeatures",
        "ms-settings:optionalfeatures",
    ),
    ("SettingsPageOtherUsers", "ms-settings:assignedaccess"),
    ("SettingsPagePCSystemAutoPlay", "ms-settings:autoplay"),
    ("SettingsPagePCSystemBluetooth", "ms-settings:bluetooth"), // manual
    (
        "SettingsPagePCSystemDeviceSettings",
        "ms-settings:mousetouchpad",
    ),
    (
        "SettingsPagePCSystemDevices",
        "ms-settings:connecteddevices",
    ), // manual
    ("SettingsPagePCSystemDisplay", "ms-settings:display"),
    ("SettingsPagePCSystemDisplayRemote", "ms-settings:display"), // manual
    (
        "SettingsPagePasskeysManagement",
        "ms-settings:passkeys-advancedoptions",
    ),
    (
        "SettingsPagePersonalization60813048",
        "ms-settings:personalization-contextmenu",
    ),
    (
        "SettingsPagePersonalizationTextInput",
        "ms-settings:personalization-textinput",
    ),
    (
        "SettingsPagePersonalizeCopilot",
        "ms-settings:personalization-copilot",
    ),
    ("SettingsPagePowerAndBattery", "ms-settings:batterysaver"),
    (
        "SettingsPagePrivacyAccountInfo",
        "ms-settings:privacy-accountinfo",
    ),
    (
        "SettingsPagePrivacyActivityHistory",
        "ms-settings:privacy-activityhistory",
    ),
    (
        "SettingsPagePrivacyAppDiagnostics",
        "ms-settings:privacy-appdiagnostics",
    ),
    (
        "SettingsPagePrivacyAppRequestedDownloads",
        "ms-settings:privacy-automaticfiledownloads",
    ),
    (
        "SettingsPagePrivacyBackgroundApps",
        "ms-settings:privacy-backgroundapps",
    ),
    (
        "SettingsPagePrivacyBroadFileSystemAccess",
        "ms-settings:privacy-broadfilesystemaccess",
    ),
    (
        "SettingsPagePrivacyCalendar",
        "ms-settings:privacy-calendar",
    ),
    (
        "SettingsPagePrivacyCallHistory",
        "ms-settings:privacy-callhistory",
    ),
    (
        "SettingsPagePrivacyContacts",
        "ms-settings:privacy-contacts",
    ),
    (
        "SettingsPagePrivacyCustomPeripherals",
        "ms-settings:privacy-customdevices",
    ),
    (
        "SettingsPagePrivacyDocuments",
        "ms-settings:privacy-documents",
    ),
    (
        "SettingsPagePrivacyDownloadsFolder",
        "ms-settings:privacy-downloadsfolder",
    ),
    ("SettingsPagePrivacyEmail", "ms-settings:privacy-email"),
    (
        "SettingsPagePrivacyForegroundTextAccess",
        "ms-settings:privacy-foregroundtextaccess",
    ),
    ("SettingsPagePrivacyGaze", "ms-settings:privacy-eyetracker"),
    ("SettingsPagePrivacyGeneral", "ms-settings:privacy-general"),
    (
        "SettingsPagePrivacyGraphicsCaptureProgrammatic",
        "ms-settings:privacy-graphicscaptureprogrammatic",
    ),
    (
        "SettingsPagePrivacyGraphicsCaptureWithoutBorder",
        "ms-settings:privacy-graphicscapturewithoutborder",
    ),
    (
        "SettingsPagePrivacyHumanPresence",
        "ms-settings:privacy-presencesensing",
    ),
    (
        "SettingsPagePrivacyLocation",
        "ms-settings:privacy-location",
    ),
    (
        "SettingsPagePrivacyMessaging",
        "ms-settings:privacy-messaging",
    ),
    (
        "SettingsPagePrivacyMicrophone",
        "ms-settings:privacy-microphone",
    ),
    (
        "SettingsPagePrivacyMotionData",
        "ms-settings:privacy-motion",
    ),
    (
        "SettingsPagePrivacyMusicLibrary",
        "ms-settings:privacy-musiclibrary",
    ),
    (
        "SettingsPagePrivacyNotifications",
        "ms-settings:privacy-notifications",
    ),
    (
        "SettingsPagePrivacyPasskeys",
        "ms-settings:privacy-passkeys",
    ),
    (
        "SettingsPagePrivacyPersonalization",
        "ms-settings:privacy-speechtyping",
    ),
    (
        "SettingsPagePrivacyPhoneCall",
        "ms-settings:privacy-phonecalls",
    ),
    (
        "SettingsPagePrivacyPictures",
        "ms-settings:privacy-pictures",
    ),
    ("SettingsPagePrivacyRadios", "ms-settings:privacy-radios"),
    (
        "SettingsPagePrivacySIUFSettings",
        "ms-settings:privacy-feedback",
    ),
    ("SettingsPagePrivacySpeech", "ms-settings:privacy-speech"),
    (
        "SettingsPagePrivacySystemAIModels",
        "ms-settings:privacy-systemaimodels",
    ),
    ("SettingsPagePrivacyTasks", "ms-settings:privacy-tasks"),
    ("SettingsPagePrivacyVideos", "ms-settings:privacy-videos"),
    (
        "SettingsPagePrivacyVoiceActivation",
        "ms-settings:privacy-voiceactivation",
    ),
    ("SettingsPagePrivacyWebcam", "ms-settings:privacy-webcam"),
    ("SettingsPageRadialController", "ms-settings:wheel"),
    (
        "SettingsPageRationalizedSearchSettings",
        "ms-settings:cortana-windowssearch",
    ),
    ("SettingsPageRemoteDesktop", "ms-settings:remotedesktop"),
    (
        "SettingsPageRestoreDeveloperOptions",
        "ms-settings:developers",
    ),
    ("SettingsPageRestoreMusUpdate", "ms-settings:windowsupdate"),
    ("SettingsPageRestoreOneBackup", "ms-settings:backup"), // manual
    ("SettingsPageRestoreRestore", "ms-settings:recovery"),
    ("SettingsPageResume", "ms-settings:system-resume"),
    (
        "SettingsPageSearchIndex",
        "ms-settings:cortana-windowssearch",
    ), // manual
    (
        "SettingsPageSearchPermissionsAndHistory",
        "ms-settings:search-permissions",
    ),
    (
        "SettingsPageSecurityBaselineCheck",
        "ms-settings:security-baseline",
    ),
    (
        "SettingsPageSecurityDeviceProtection",
        "ms-settings:security-deviceprotection",
    ),
    (
        "SettingsPageSecurityVirusThreat",
        "ms-settings:security-virusandthreatprotection",
    ),
    ("SettingsPageSharedExperiences", "ms-settings:crossdevice"),
    ("SettingsPageSignInOptions", "ms-settings:signinoptions"),
    ("SettingsPageSpeech", "ms-settings:speech"),
    ("SettingsPageStart", "ms-settings:personalization-start"),
    ("SettingsPageStartup", "ms-settings:startupapps"),
    (
        "SettingsPageStorageSenseStorageOverview",
        "ms-settings:savelocations",
    ),
    (
        "SettingsPageSystemComponents",
        "ms-settings:systemcomponents",
    ),
    ("SettingsPageTaskbar", "ms-settings:taskbar"),
    ("SettingsPageThemes", "ms-settings:themes"),
    ("SettingsPageTimeRegionDateTime", "ms-settings:dateandtime"),
    (
        "SettingsPageTimeRegionKeyboard",
        "ms-settings:devicestyping-hwkbtextsuggestions",
    ),
    (
        "SettingsPageTimeRegionLanguage",
        "ms-settings:regionlanguage",
    ), // manual
    ("SettingsPageTimeRegionSpelling", "ms-settings:typing"), // manual
    ("SettingsPageTroubleshoot", "ms-settings:troubleshoot"),
    ("SettingsPageUsb", "ms-settings:usb"),
    ("SettingsPageUserIntent", "ms-settings:deviceusage"),
    ("SettingsPageVideo", "ms-settings:videoplayback"),
    ("SettingsPageWindowsDefender", "ms-settings:windowsdefender"),
    ("SettingsPageWorkAccess", "ms-settings:workplace"),
    ("SettingsPageYourFamilyGroup", "ms-settings:family-group"),
];
