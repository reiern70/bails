import { afterEach, beforeAll, describe, expect, test, vi } from 'vitest';

import type { BailsApi } from '../src/host.ts';

/** The functions the widgets register with the page's client, by name. */
const registered = new Map<string, (...args: never[]) => unknown>();
const bails: BailsApi = {
	fire: () => true,
	register: (name, fn) => void registered.set(name, fn),
	onNodeAdded: () => () => undefined,
	onNodeRemoving: () => () => undefined,
	onMessage: () => () => undefined
};

/** The notifications' module and the mounter, loaded once the page has its client, as a page loads them. */
async function modules() {
	const [notifications, mount] = await Promise.all([
		import('../src/widgets/notifications.ts'),
		import('../src/mount.ts')
	]);
	return { ...notifications, mounter: mount.mounter };
}

/** antilia.notifications.show, as an answer's call reaches it. */
function show(notification: object) {
	const fn = registered.get('antilia.notifications.show') as unknown as (notification: object) => void;
	expect(fn, 'registered with the client').toBeTypeOf('function');
	fn(notification);
}

/** The markup bails_widgets::Notifications writes. */
function markup(id: string, extra: object = {}): string {
	const options = {
		position: 'top-right',
		timeout: 5000,
		errorTimeout: 0,
		max: 5,
		pauseOnHover: true,
		closeLabel: 'Cerrar',
		label: 'Notificaciones',
		titles: { success: 'Éxito', error: 'Error', warning: 'Advertencia', info: 'Información' },
		...extra
	};
	return `<div id="${id}" data-antilia="notifications" data-antilia-options='${JSON.stringify(options)}'></div>`;
}

/** The notifications shown in the element, as their titles and texts. */
function shown(id: string) {
	return Array.from(document.querySelectorAll(`#${id} .antilia-notification`), (notification) => ({
		title: notification.querySelector('.antilia-notification-title')?.textContent,
		body: notification.querySelector('.antilia-notification-body')?.textContent
	}));
}

beforeAll(() => {
	window.Bails = bails;
});

afterEach(async () => {
	(await modules()).mounter.stop(document.documentElement);
	document.body.innerHTML = '';
	vi.restoreAllMocks();
});

describe('the notifications', () => {
	test('start on the page with the feedback messages their options give, as text, titled by their level', async () => {
		document.body.innerHTML = markup('notifications', {
			show: [
				{ type: 'error', body: 'The <b>name</b> is required.' },
				{ type: 'info', title: 'Hola', body: 'Bienvenido.' }
			]
		});
		const { mounter } = await modules();
		mounter.start(document.documentElement);

		expect(shown('notifications')).toEqual([
			{ title: 'Hola', body: 'Bienvenido.' },
			{ title: 'Error', body: 'The <b>name</b> is required.' }
		]);
		expect(document.querySelector('#notifications b')).toBeNull();
		expect(document.querySelector('#notifications .antilia-notification-close')?.getAttribute('title')).toBe(
			'Cerrar'
		);
		expect(document.querySelector('#notifications section')?.getAttribute('aria-label')).toBe('Notificaciones');
	});

	test('show those the calls of the answers send', async () => {
		document.body.innerHTML = markup('notifications');
		const { mounter } = await modules();
		mounter.start(document.documentElement);

		show({ type: 'success', body: 'Ada was added.' });
		show({ type: 'warning', title: 'Careful', body: 'Almost full.', timeout: 0 });

		expect(shown('notifications')).toEqual([
			{ title: 'Careful', body: 'Almost full.' },
			{ title: 'Éxito', body: 'Ada was added.' }
		]);
	});

	test('started anew by an update, the new ones show the calls', async () => {
		document.body.innerHTML = markup('old');
		const { mounter } = await modules();
		mounter.start(document.documentElement);
		const old = document.getElementById('old')!;
		mounter.stop(old);
		old.outerHTML = markup('new');
		mounter.start(document.documentElement);

		show({ type: 'info', body: 'Hello.' });

		expect(shown('new')).toEqual([{ title: 'Información', body: 'Hello.' }]);
	});

	test('a call without notifications in the page logs an error', async () => {
		const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		await modules();

		show({ type: 'info', body: 'Lost.' });

		expect(error).toHaveBeenCalledWith(
			expect.stringContaining('antilia.notifications.show: the page has no notifications'),
			undefined
		);
	});

	test('stopped, they take their stacks out', async () => {
		document.body.innerHTML = markup('notifications');
		const { mounter } = await modules();
		mounter.start(document.documentElement);
		show({ type: 'info', body: 'Hello.' });
		expect(document.querySelectorAll('#notifications section')).toHaveLength(1);

		mounter.stop(document.getElementById('notifications')!);

		expect(document.querySelectorAll('#notifications section')).toHaveLength(0);
	});
});
