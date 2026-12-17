import sitemap from '@astrojs/sitemap';
import starlight from '@astrojs/starlight';
import svelte from '@astrojs/svelte';
import { readdirSync } from 'node:fs';
import { defineConfig } from 'astro/config';
import starlightLinksValidator from 'starlight-links-validator';
import starlightLlmsTxt from 'starlight-llms-txt';

const guides = Object.fromEntries(
	readdirSync(new URL('../docs/migrations/', import.meta.url))
		.filter((name) => name !== 'index.md' && name.endsWith('.md'))
		.map((name) => [
			`/migrations/${name.slice(0, -3)}`,
			`https://github.com/birdorbs/quillmark/blob/main/docs/migrations/${name}`
		])
);

export default defineConfig({
	site: 'https://quillmark.dev',
	trailingSlash: 'always',
	redirects: {
		'/getting-started/typst-to-word': '/typst-to-word/',
		'/typst-to-word/cli': '/typst-to-word/',
		'/getting-started/glossary': '/getting-started/concepts/#terms',
		'/quills/seeding': '/quills/quill-yaml-reference/#card-level-seed',
		'/quills/quillmark': '/quills/claude-code/',
		'/quills/quillkit': '/quills/claude-code/',
		'/cli/reference': 'https://github.com/birdorbs/quillmark/blob/main/crates/bindings/cli/README.md',
		'/quills/quillkit-reference': 'https://github.com/birdorbs/quillmark-js/blob/main/packages/cli/README.md',
		'/integration/programmatic': '/integration/',
		'/integration/error-handling': '/reference/diagnostic-codes/',
		'/integration/live-preview': 'https://github.com/birdorbs/quillmark/blob/main/crates/bindings/wasm/README.md',
		'/integration/javascript': 'https://github.com/birdorbs/quillmark/blob/main/crates/bindings/wasm/README.md',
		'/integration/python': 'https://github.com/birdorbs/quillmark/blob/main/crates/bindings/python/README.md',
		'/embed/svelte': 'https://github.com/birdorbs/quillmark-js/blob/main/packages/svelte/README.md',
		'/embed/customizing': 'https://github.com/birdorbs/quillmark-js/blob/main/packages/svelte/README.md',
		'/embed/theming': 'https://github.com/birdorbs/quillmark-js/blob/main/packages/svelte/THEMING.md',
		'/embed/quivers': 'https://github.com/birdorbs/quillmark-js/blob/main/packages/quiver/README.md',
		'/embed/fonts': 'https://github.com/birdorbs/quillmark-js/blob/main/packages/fonts/README.md',
		'/embed/collab': 'https://github.com/birdorbs/quillmark-js/blob/main/packages/collab/README.md',
		'/reference/markdown-spec': 'https://github.com/birdorbs/quillmark/blob/main/prose/references/markdown-spec.md',
		'/migrations': 'https://github.com/birdorbs/quillmark/blob/main/docs/migrations/index.md',
		...guides
	},
	integrations: [
		// Replaces Starlight's own sitemap, which it adds only when none is configured, to list the gallery `npm run gallery` builds outside Astro.
		sitemap({ customPages: ['https://quillmark.dev/gallery/'] }),
		starlight({
			title: 'Quillmark',
			description:
				'Quillmark is an open-source framework for document templates people fill in: typed fields, a Typst layout or PDF form, a form editor with live preview, and validated PDF, SVG, PNG or Word out.',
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
						content: 'The Quillmark wordmark beside a memorandum page rendered from Markdown.'
					}
				},
				{ tag: 'meta', attrs: { name: 'twitter:card', content: 'summary_large_image' } }
			],
			customCss: ['./src/styles/site.css'],
			components: { Hero: './src/components/Hero.astro', Footer: './src/components/Footer.astro' },
			plugins: [
				starlightLinksValidator(),
				// The small set leaves out the lookup pages: rawContent skips the plugin's minifier.
				starlightLlmsTxt({ rawContent: true, exclude: ['reference/diagnostic-codes', 'quills/versioning'] })
			],
			sidebar: [
				{ label: 'Start', items: ['getting-started/quickstart', 'getting-started/why', 'getting-started/concepts'] },
				{
					label: 'Build a quill',
					items: [
						'quills/creating-quills',
						'quills/claude-code',
						'quills/wrapping-typst-templates',
						'quills/typst-backend',
						'quills/acroform-backend',
						'quills/versioning'
					]
				},
				{ label: 'Quillmark App', items: ['app', 'app/deploy', 'app/api'] },
				{
					label: 'Build it into your app',
					items: [
						'embed/editor',
						'integration',
						'integration/llm',
						'integration/persistence',
						'integration/operations'
					]
				},
				{
					label: 'Reference',
					items: [
						'quills/quill-yaml-reference',
						'app/config',
						'authoring/markdown-syntax',
						'authoring/card-yaml',
						'quills/editor-regions',
						'reference/diagnostic-codes'
					]
				},
				{ label: 'Typst to Word', link: '/typst-to-word/' }
			]
		}),
		svelte()
	],
	vite: {
		optimizeDeps: { exclude: ['@quillmark/wasm', '@quillmark/fonts'] },
		worker: { format: 'es' }
	}
});
