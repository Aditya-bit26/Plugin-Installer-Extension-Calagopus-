import { faPlug } from '@fortawesome/free-solid-svg-icons';
import { Extension, ExtensionContext } from 'shared';
import type { IconLike } from '@/elements/data-display/Icon.tsx';
import AdminCardSummary from './components/AdminCardSummary.tsx';
import AdminConfigPage from './components/AdminConfigPage.tsx';
import PluginsPage from './components/PluginsPage.tsx';
import { getExtTranslations } from './translations.ts';
import './app.css';

class DevAdiPluginInstallerExtension extends Extension {
  public cardConfigurationPage: React.FC | null = AdminConfigPage;
  public cardComponent: React.FC | null = AdminCardSummary;
  public cardPreviewComponent: React.FC | null = null;
  public cardIcon: IconLike | null = faPlug;

  public initialize(ctx: ExtensionContext): void {
    ctx.extensionRegistry.permissionIcons.addServerPermissionIcon('plugins', faPlug);

    ctx.extensionRegistry.enterRoutes((routes) =>
      routes.addServerRoute({
        name: () => getExtTranslations().t('pages.server.plugins.title', {}),
        icon: faPlug,
        path: '/plugins',
        element: PluginsPage,
        permission: 'plugins.read',
      }),
    );
  }
}

export default new DevAdiPluginInstallerExtension();
