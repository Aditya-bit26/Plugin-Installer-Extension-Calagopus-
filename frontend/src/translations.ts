import { defineEnglishItem, defineTranslations } from 'shared';

const translations = defineTranslations({
  items: {
    plugin: defineEnglishItem('plugin', 'plugins'),
    update: defineEnglishItem('update', 'updates'),
  },
  translations: {
    pages: {
      server: {
        plugins: {
          title: 'Plugins',
          subtitle: 'Browse, install, update, and manage server plugins.',
          tabs: {
            browse: 'Browse',
            installed: 'Installed',
            history: 'History',
          },
          quickAction: {
            browse: 'Browse Plugins',
            checkUpdates: 'Check Plugin Updates',
          },
          banner: {
            restartRequired: 'Plugin changes were made. Restart your server to apply them.',
            restartNow: 'Restart Server',
            dismiss: 'Dismiss',
          },
          detect: {
            label: 'Server Environment',
            detected: 'Detected',
            override: 'Manual Override',
            unknown: 'Unknown',
            redetect: 'Re-detect',
            editOverride: 'Change',
            clearOverride: 'Use Auto-Detected',
            modalTitle: 'Override Server Environment',
            platformLabel: 'Server Fork / Platform',
            versionLabel: 'Minecraft Version',
          },
          browse: {
            searchPlaceholder: 'Search plugins...',
            sourceAll: 'All Sources',
            anyVersion: 'Any Version',
            anyPlatform: 'Any Platform',
            installSmart: 'Install',
            updateInstalled: 'Update',
            installedBadge: 'Installed',
            versions: 'Versions',
            externalOnly: 'External Download',
            premium: 'Premium',
            directUrlButton: 'Install from URL',
            noResults: 'No plugins matched your search filters.',
          },
          installed: {
            checkUpdates: 'Check Updates',
            identifyUnknown: 'Identify JARs',
            updateAll: 'Update All ({count})',
            exportManifest: 'Export List',
            importManifest: 'Import List',
            filterPlaceholder: 'Filter installed plugins...',
            noPlugins: 'No plugin JARs found in /plugins.',
            openConfig: 'Config',
            pin: 'Pin version',
            unpin: 'Unpin version',
            enable: 'Enable',
            disable: 'Disable',
            remove: 'Remove',
            confirmRemoveTitle: 'Remove Plugin',
            deleteConfigCheckbox: 'Also delete configuration folder (/plugins/{folder})',
            bulkEnable: 'Enable Selected',
            bulkDisable: 'Disable Selected',
            bulkRemove: 'Remove Selected',
          },
          history: {
            empty: 'No plugin changes recorded yet.',
            rollback: 'Rollback',
          },
          admin: {
            title: 'Plugin Installer Settings',
            save: 'Save Settings',
            saved: 'Plugin Installer settings saved.',
          },
        },
      },
    },
  },
});

export const useExtTranslations = translations.useTranslations.bind(translations);
export const getExtTranslations = translations.getTranslations.bind(translations);

export default translations;
