import type { PluginUiModule } from '../../plugin-ui/types'
import { ObjectSetupPanel, WebDavSetupPanel } from './SetupPanels'

/** provider-opendal-extra 插件：OSS/COS/WebDAV 三个配置面板贡献。 */
export const setupPanels: PluginUiModule['setupPanels'] = [
  {
    id: 'setup.oss',
    pluginId: 'provider-opendal-extra',
    title: '阿里云 OSS',
    component: (props) => <ObjectSetupPanel {...props} provider="oss" />,
    builtin: false,
  },
  {
    id: 'setup.cos',
    pluginId: 'provider-opendal-extra',
    title: '腾讯云 COS',
    component: (props) => <ObjectSetupPanel {...props} provider="cos" />,
    builtin: false,
  },
  {
    id: 'setup.webdav',
    pluginId: 'provider-opendal-extra',
    title: 'WebDAV',
    component: WebDavSetupPanel,
    builtin: false,
  },
]
