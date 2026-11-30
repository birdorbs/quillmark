import starlight from '@astrojs/starlight';
import svelte from '@astrojs/svelte';
import { defineConfig } from 'astro/config';
import starlightLinksValidator from 'starlight-links-validator';
import starlightLlmsTxt from 'starlight-llms-txt';

export default defineConfig({
	site: 'https://quillmark.dev',
	trailingSlash: 'always',
	integrations: [
		starlight({
			title: 'quillmark',
			description:
				'quillmark is a schema-driven document framework: Markdown in, typeset PDF, SVG, PNG and Word out, through Typst or an existing PDF form.',
			logo: {
				light: './public/assets/logo-on-light.svg',
				dark: './public/assets/logo-on-dark.svg'
			},
			favicon: '/assets/logo.svg',
			social: [
				{ icon: 'github', label: 'GitHub', href: 'https://github.com/birdorbs/quillmark' }
			],
			head: [
				{ tag: 'meta', attrs: { property: 'og:image', content: 'https://quillmark.dev/assets/og.png' } },
				{ tag: 'meta', attrs: { name: 'twitter:card', content: 'summary_large_image' } }
			],
			customCss: ['./src/styles/site.css'],
			plugins: [starlightLinksValidator(), starlightLlmsTxt({ rawContent: true })],
			sidebar: [
				{
					label: 'Getting Started',
					items: ['getting-started/quickstart', 'getting-started/concepts', 'getting-started/glossary']
				},
				{ label: 'Authoring', items: ['authoring/markdown-syntax', 'authoring/card-yaml'] },
				{
					label: 'Quills',
					items: [
						'quills/creating-quills',
						'quills/quillkit',
						'quills/quill-yaml-reference',
						'quills/seeding',
						'quills/typst-backend',
						'quills/editor-regions',
						'quills/acroform-backend',
						'quills/versioning'
					]
				},
				{
					label: 'Integrating',
					items: [
						'integration',
						'integration/editor',
						'integration/programmatic',
						'integration/llm-authoring',
						'integration/error-handling',
						'integration/persistence',
						'integration/operations',
						'integration/live-preview'
					]
				},
				{ label: 'CLI', items: ['cli/reference'] },
				{ label: 'Reference', items: ['reference/markdown-spec', 'reference/diagnostic-codes'] },
				{ label: 'Migration', link: '/migrations/' }
			]
		}),
		svelte()
	],
	vite: {
		optimizeDeps: { exclude: ['@quillmark/wasm', '@quillmark/fonts'] }
	}
});
