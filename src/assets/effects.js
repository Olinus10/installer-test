// Small visual effects, loaded once when the installer starts.
(function () {
    if (window.wcoEffects) return;
    window.wcoEffects = true;

    // Copy text to the clipboard when an element with data-copy is clicked.
    // Done here (not from Rust) because clipboard access needs a real click.
    document.addEventListener('click', function (e) {
        var el = e.target.closest && e.target.closest('[data-copy]');
        if (!el) return;
        var text = el.getAttribute('data-copy');
        var copied = function () {
            el.classList.add('copied');
            setTimeout(function () { el.classList.remove('copied'); }, 1500);
        };
        var fallback = function () {
            var area = document.createElement('textarea');
            area.value = text;
            area.style.position = 'fixed';
            area.style.opacity = '0';
            document.body.appendChild(area);
            area.select();
            try { if (document.execCommand('copy')) copied(); } catch (_) {}
            area.remove();
        };
        if (navigator.clipboard && navigator.clipboard.writeText) {
            navigator.clipboard.writeText(text).then(copied, fallback);
        } else {
            fallback();
        }
    });

    // Preset cards tilt towards the mouse
    var tilted = null;
    document.addEventListener('mousemove', function (e) {
        var card = e.target.closest ? e.target.closest('.preset-card') : null;
        if (tilted && tilted !== card) {
            tilted.style.removeProperty('--tilt-x');
            tilted.style.removeProperty('--tilt-y');
        }
        tilted = card;
        if (!card) return;
        var r = card.getBoundingClientRect();
        var x = (e.clientX - r.left) / r.width - 0.5;
        var y = (e.clientY - r.top) / r.height - 0.5;
        card.style.setProperty('--tilt-x', (-y * 10).toFixed(1) + 'deg');
        card.style.setProperty('--tilt-y', (x * 10).toFixed(1) + 'deg');
    });

    // Sidebar: mark the section that is currently on screen
    var markSection = function () {
        var buttons = document.querySelectorAll('.sidebar-button[data-section]');
        if (!buttons.length) return;
        // First section by default; none when the page has no sections (Performance, Settings)
        var first = buttons[0].dataset.section;
        var current = document.getElementById('section-' + first) ? first : null;
        buttons.forEach(function (b) {
            var section = document.getElementById('section-' + b.dataset.section);
            if (section && section.getBoundingClientRect().top < window.innerHeight * 0.4) {
                current = b.dataset.section;
            }
        });
        buttons.forEach(function (b) {
            b.setAttribute('aria-current', b.dataset.section === current ? 'true' : 'false');
        });
    };
    document.addEventListener('scroll', markSection, true);
    new MutationObserver(markSection).observe(document.body, { childList: true, subtree: true });

    // Pixel particles burst from (x, y), fly to the Install button and are collected by it
    window.wcoFly = function (x, y, color) {
        var target = document.querySelector('.install-target');
        if (!target) return;
        var t = target.getBoundingClientRect();
        var dx = t.left + t.width / 2 - x;
        var dy = t.top + t.height / 2 - y;
        var colors = color === 'gold'
            ? ['#f2b33d', '#ffd97a', '#fff6dc']
            : ['#5cb860', '#9be39e', '#e8ffe9'];
        var count = 20;
        var first = true;

        for (var i = 0; i < count; i++) {
            var p = document.createElement('div');
            var size = [6, 8, 10][i % 3];
            var c = colors[i % colors.length];
            p.className = 'fly-particle';
            p.style.width = size + 'px';
            p.style.height = size + 'px';
            p.style.left = (x - size / 2) + 'px';
            p.style.top = (y - size / 2) + 'px';
            p.style.background = c;
            p.style.boxShadow = '0 0 6px ' + c;
            document.body.appendChild(p);

            // Burst outwards, then follow a curve to the button
            var angle = Math.random() * Math.PI * 2;
            var dist = 24 + Math.random() * 40;
            var bx = Math.cos(angle) * dist;
            var by = Math.sin(angle) * dist;
            var cx = bx + dx * 0.5 + (Math.random() - 0.5) * 240;
            var cy = by + dy * 0.5 - 100 - Math.random() * 120;
            var frames = [
                { transform: 'translate(0px, 0px) scale(0.3)', opacity: 0, offset: 0 },
                { transform: 'translate(' + bx + 'px, ' + by + 'px) scale(1)', opacity: 1, offset: 0.2 }
            ];
            for (var k = 1; k <= 10; k++) {
                var s = k / 10;
                var qx = (1 - s) * (1 - s) * bx + 2 * (1 - s) * s * cx + s * s * dx;
                var qy = (1 - s) * (1 - s) * by + 2 * (1 - s) * s * cy + s * s * dy;
                // Whole pixels keep the pixel-art look while moving
                frames.push({
                    transform: 'translate(' + Math.round(qx) + 'px, ' + Math.round(qy) + 'px) scale(' + (1 - 0.5 * s) + ')',
                    opacity: k === 10 ? 0.6 : 1,
                    offset: 0.2 + 0.8 * s
                });
            }
            var anim = p.animate(frames, {
                duration: 850 + Math.random() * 350,
                delay: i * 30,
                easing: 'ease-in',
                fill: 'both'
            });
            anim.onfinish = (function (particle) {
                return function () {
                    particle.remove();
                    if (first) {
                        first = false;
                        target.classList.remove('collecting');
                        void target.offsetWidth; // restart the animation
                        target.classList.add('collecting');
                        setTimeout(function () { target.classList.remove('collecting'); }, 900);
                    }
                };
            })(p);
        }
    };
})();
