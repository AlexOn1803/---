// Context menu for Nilesoft Shell (https://nilesoft.org/docs).
// firstlogon.ps1 copies this file over "C:\Program Files\Nilesoft Shell\shell.nss"
// (the original is kept as shell.nss.orig). Edit, then Ctrl+Right-click to reload.

settings
{
	priority = 1
	exclude.where = !process.is_explorer
	showdelay = 150
	modify.remove.duplicate = 1
	tip.enabled = true
}

// ------------------------------------------------------------------ look: "macOS Green"
// Follows the Windows mode: dark colours when Windows is dark, light ones when it is light.
// sys.dark is true in dark mode. The accent (selected item) is #1E8449, as in config.json.
theme
{
	name = "modern"
	dark = sys.dark
	view = view.compact

	background
	{
		color = sys.dark ? #2c2c2f : #f8f8fa
		opacity = sys.dark ? 86 : 90
		effect = 3            // 0 none, 1 transparent, 2 blur, 3 acrylic, 4 mica
	}
	border
	{
		enabled = true
		size = 1
		color = sys.dark ? #48484c : #d4d4d8
		radius = 3            // 0..3: rounded corners
	}
	shadow
	{
		enabled = true
		size = 10
		opacity = sys.dark ? 40 : 18
	}
	item
	{
		radius = 3
		text
		{
			normal = sys.dark ? #ececec : #1c1c1e
			select = #ffffff
			normal.disabled = sys.dark ? #6e6e73 : #a1a1a6
			select.disabled = #d0e8d9
		}
		back
		{
			select = #1e8449
		}
	}
	separator
	{
		color = sys.dark ? #48484a : #d1d1d6
	}
	font
	{
		name = "Segoe UI Variable Text"
		size = 13
	}
}

// ------------------------------------------------------------------ remove clutter
// Wildcards and | are allowed. Comment out a line to keep that item.
remove(find = "Share|Поділитися")
remove(find = "*OneDrive*")
remove(find = "*Clipchamp*")
remove(find = "*Copilot*")
remove(find = "Give access to|Надати доступ")
remove(find = "Include in library|Додати до бібліотеки")
remove(find = "Restore previous versions|Відновити попередні версії")
remove(find = "Cast to Device|Передати на пристрій")

// ------------------------------------------------------------------ own items
// PanelMy adds "Відкрити в провіднику PanelMy" itself (registry key PanelMy.open), so it is not repeated here.
item(type = 'desktop'
     title = 'PanelMy: налаштування'
     image = 'C:\MyPanel\PanelMy.exe'
     where = path.exists('C:\MyPanel\PanelMy.exe')
     cmd = 'C:\MyPanel\PanelMy.exe'
     pos = 0)

menu(type = 'file|dir|back|desktop' title = 'Інструменти' pos = 1)
{
	item(title = 'Копіювати шлях' cmd = command.copy(sel.path))
	item(title = "Копіювати ім'я" cmd = command.copy(sel.file.name) where = sel.count == 1)
	separator
	item(title = 'Термінал тут' cmd = 'wt.exe' args = '-d "@sel.dir"')
	item(title = 'PowerShell тут' cmd = 'powershell.exe' args = '-NoExit -Command Set-Location -LiteralPath "@sel.dir"')
	separator
	// Explorer starts again by itself after it is stopped
	item(title = 'Перезапустити провідник' cmd = 'powershell.exe' args = '-WindowStyle Hidden -Command Stop-Process -Name explorer -Force')
}

menu(type = 'file' mode = 'single' title = 'Хеш файлу' pos = 2)
{
	item(title = 'SHA-256' cmd = 'powershell.exe'
	     args = '-NoExit -Command (Get-FileHash -Algorithm SHA256 -LiteralPath "@sel.path").Hash | Tee-Object -Variable h; Set-Clipboard $h')
	item(title = 'MD5' cmd = 'powershell.exe'
	     args = '-NoExit -Command (Get-FileHash -Algorithm MD5 -LiteralPath "@sel.path").Hash | Tee-Object -Variable h; Set-Clipboard $h')
}

// Desktop: quick system links
menu(type = 'desktop' title = 'Система' pos = 3)
{
	item(title = 'Диспетчер завдань' cmd = 'taskmgr.exe')
	item(title = 'Параметри'         cmd = 'ms-settings:')
	item(title = 'Панель керування'  cmd = 'control.exe')
	item(title = 'Диспетчер пристроїв' cmd = 'devmgmt.msc')
}
