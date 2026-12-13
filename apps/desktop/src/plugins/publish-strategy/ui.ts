import type { PluginUiModule } from '../../plugin-ui/types'
import { PublishPage } from './PublishPage'

/** publish-strategy 插件页面贡献：发布页。禁用插件后由 PageHost 返回空，导航随贡献点消失。 */
export const pages: PluginUiModule['pages'] = [
  { id: 'publish', pluginId: 'publish-strategy', title: '上传', component: PublishPage, builtin: false, order: 10, icon: 'Upload' },
]
