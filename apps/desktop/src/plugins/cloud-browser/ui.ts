import type { PluginUiModule } from '../../plugin-ui/types'
import { GalleryPage } from './GalleryPage'

/** cloud-browser 插件页面贡献：云端文件页。禁用插件后由 PageHost 返回空，导航随贡献点消失。 */
export const pages: PluginUiModule['pages'] = [
  { id: 'gallery', pluginId: 'cloud-browser', title: '云端文件', component: GalleryPage, builtin: false, order: 40, icon: 'Images' },
]
