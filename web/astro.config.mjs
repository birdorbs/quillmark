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
				{ tag: 'meta', attrs: { property: 'og:image:width', content: '1200' } },
				{ tag: 'meta', attrs: { property: 'og:image:height', content: '630' } },
				{
					tag: 'meta',
					attrs: {
						property: 'og:image:alt',
						content: 'The quillmark wordmark beside a memorandum page rendered from Markdown.'
					}
				},
				{ tag: 'meta', attrs: { name: 'twitter:card', content: 'summary_large_image' } }
			],
			customCss: ['./src/styles/site.css'],
			components: { Hero: './src/components/Hero.astro', Footer: './src/components/Footer.astro' },
			plugins: [starlightLinksValidator(), starlightLlmsTxt({ rawContent: true })],
			sidebar: [
				{
					label: 'Start',
					items: ['getting-started/quickstart', 'getting-started/concepts', 'getting-started/glossary']
				},
				{
					label: 'Build a quill',
					items: [
						'quills/creating-quills',
						'quills/quillkit',
						'quills/claude-code',
						'quills/seeding',
						'quills/typst-backend',
						'quills/editor-regions',
						'quills/acroform-backend',
						'quills/versioning'
					]
				},
				{ label: 'Write a document', items: ['authoring/markdown-syntax', 'authoring/card-yaml'] },
				{
					label: 'Embed in an app',
					items: [
						'embed/editor',
						'embed/svelte',
						'embed/theming',
						'embed/customizing',
						'embed/quivers',
						'embed/fonts',
						'embed/collab',
						'integration/live-preview'
					]
				},
				{
					label: 'Render from code',
					items: [
						'integration',
						'integration/programmatic',
						'integration/llm-authoring',
						'integration/error-handling',
						'integration/persistence',
						'integration/operations',
						'integration/python',
						'integration/javascript'
					]
				},
				{
					label: 'Reference',
					items: [
						'quills/quill-yaml-reference',
						'quills/quillkit-reference',
						'cli/reference',
						'reference/markdown-spec',
						'reference/diagnostic-codes'
					]
				},
				{ label: 'Migration', link: '/migrations/' }
			]
		}),
		svelte()
	],
	vite: {
		optimizeDeps: { exclude: ['@quillmark/wasm', '@quillmark/fonts'] }
	}
});
