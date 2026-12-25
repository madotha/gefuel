import js from '@eslint/js';
import svelte from 'eslint-plugin-svelte';
import globals from 'globals';
import ts from 'typescript-eslint';

export default ts.config(
	{
		ignores: [
			'build/',
			'.svelte-kit/',
			'src/lib/paraglide/',
			'node_modules/',
			'src/lib/api/schema.d.ts',
			'test-results/'
		]
	},
	js.configs.recommended,
	...ts.configs.recommended,
	...svelte.configs.recommended,
	{
		languageOptions: { globals: { ...globals.browser, ...globals.node } }
	},
	{
		files: ['**/*.svelte', '**/*.svelte.ts'],
		languageOptions: { parserOptions: { parser: ts.parser } }
	},
	{
		files: ['src/**'],
		ignores: ['src/lib/step.ts', 'src/lib/step.test.ts'],
		rules: {
			'no-restricted-imports': [
				'error',
				{
					name: '$app/navigation',
					importNames: ['pushState'],
					message: 'Use #lib/step.ts: it waits for a page change that is not finished yet.'
				}
			]
		}
	}
);
