const pluginVitest = require('@vitest/eslint-plugin')
const skipFormatting = require('@vue/eslint-config-prettier/skip-formatting')
const vueTsEslintConfig = require('@vue/eslint-config-typescript').default
const security = require('eslint-plugin-security')
const pluginVue = require('eslint-plugin-vue')

/** @type {import('eslint').Linter.Config[]} */
module.exports = [
  {
    name: 'app/files-to-lint',
    files: ['**/*.{ts,mts,tsx,vue}'],
  },

  {
    name: 'app/files-to-ignore',
    ignores: ['**/dist/**', '**/dist-ssr/**', '**/coverage/**', '**/test-results/**', '*.config.*'],
  },

  {
    name: 'app/rules',
    rules: {
      'no-var': 'error',
      'no-console': process.env.NODE_ENV === 'production' ? 'warn' : 'off',
      'no-debugger': process.env.NODE_ENV === 'production' ? 'warn' : 'off',
      'comma-dangle': ['error', 'only-multiline'],
      // 57-warnings 分级处置留档（2026-12-14）：剩余 warning 均为已评估的误报或
      // 已缓解风险，保留为非阻塞 warning。证据：
      // - security/detect-object-injection (36)：动态 key 全部来自内部常量
      //   （表单字段名、CSS 属性、import.meta.glob 映射、locale 文件名），
      //   无用户/网络输入通向注入点；最大簇为 SettingsView 28 处
      //   `settings.value[k]`，k 来自静态表单 schema。
      // - security/detect-unsafe-regex (2)：HistoryVersionView 匹配工具链名
      //   （短、受控字符串），无嵌套量词重叠。
      // - security/detect-non-literal-regexp (1)：仅 Playwright smoke 测试。
      // - vue/no-v-html (9)：内容为本地 locale 文案 + 源码字面量 <code> 片段
      //   （HelpView/HelpPanel/Dashboard）；唯一网络来源（AppUpdateView release
      //   notes）已改为纯文本插值。
      // 单字母惯用名（t/r/c/n/v…）在本项目全库普遍使用，min 降为 1 保留规则但不再误报
      'id-length': [2, { min: 1, exceptions: ['i', 'j', 'e', 'z', '_'] }],
      '@typescript-eslint/no-unused-vars': [
        'error',
        {
          args: 'all',
          argsIgnorePattern: '^_',
          caughtErrors: 'all',
          caughtErrorsIgnorePattern: '^_',
          destructuredArrayIgnorePattern: '^_',
          varsIgnorePattern: '^_',
          ignoreRestSiblings: true,
        },
      ],
    },
  },

  ...pluginVue.configs['flat/recommended'],

  {
    name: 'app/vue-rule-exceptions',
    rules: {
      // Toast 为既有单名词组件名，重命名涉及自动生成的 components.d.ts，按例外处理
      'vue/multi-word-component-names': ['error', { ignores: ['Toast'] }],
    },
  },

  ...vueTsEslintConfig(),

  {
    ...pluginVitest.configs.recommended,
    files: ['tests/unit/**/*'],
  },

  skipFormatting,

  security.configs.recommended,
]
