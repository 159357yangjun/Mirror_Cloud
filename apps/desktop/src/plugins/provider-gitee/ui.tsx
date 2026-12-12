import type { PluginUiModule } from '../../plugin-ui/types'
import { RepositorySetupPanel } from '../../components/SetupShared'

/** provider-gitee 插件：Gitee 仓库配置面板贡献。 */
export const setupPanels: PluginUiModule['setupPanels'] = [
  {
    id: 'setup.gitee',
    pluginId: 'provider-gitee',
    title: 'Gitee',
    component: (props) => <RepositorySetupPanel {...props} provider="gitee" />,
    builtin: false,
  },
]
