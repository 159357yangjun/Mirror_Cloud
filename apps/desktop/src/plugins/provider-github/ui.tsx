import type { PluginUiModule } from '../../plugin-ui/types'
import { RepositorySetupPanel } from '../../components/SetupShared'

/** provider-github 插件：GitHub 仓库配置面板贡献。 */
export const setupPanels: PluginUiModule['setupPanels'] = [
  {
    id: 'setup.github',
    pluginId: 'provider-github',
    title: 'GitHub',
    component: (props) => <RepositorySetupPanel {...props} provider="github" />,
    builtin: false,
  },
]
