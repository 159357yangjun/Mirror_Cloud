import type { PluginUiModule } from '../../plugin-ui/types'
import { TasksPage } from './TasksPage'

/** task-console 插件页面贡献：任务页。禁用插件后由 PageHost 返回空，导航随贡献点消失。 */
export const pages: PluginUiModule['pages'] = [
  { id: 'tasks', pluginId: 'task-console', title: '任务', component: TasksPage, builtin: false, order: 50, icon: 'ListTodo' },
]
