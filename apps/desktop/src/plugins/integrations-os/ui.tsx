import type { PluginUiModule } from '../../plugin-ui/types'
import { IntegrationSettingsSection, SecuritySettingsSection } from './SettingsSections'

/** integrations-os 插件：快捷集成与接口与安全两个设置分区。 */
export const settingsSections: PluginUiModule['settingsSections'] = [
  { id: 'integration', pluginId: 'integrations-os', component: IntegrationSettingsSection, builtin: false },
  { id: 'security', pluginId: 'integrations-os', component: SecuritySettingsSection, builtin: false },
]
