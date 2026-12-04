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

// ------------------------------------------------------------------ look
theme
{
	name = "modern"
	dark = true
	view = view.compact

	background
	{
		color = #1a1b26
		opacity = 85
		effect = 3            // 0 none, 1 transparent, 2 blur, 3 acrylic, 4 mica
	}
	border
	{
		enabled = true
		size = 1
		color = #7aa2f7
		opacity = 60
		radius = 3            // 0..3: rounded corners
	}
	item
	{
		radius = 3
		text
		{
			normal = #c0caf5
			select = #ffffff
			normal.disabled = #565f89
			select.disabled = #565f89
		}
		back
		{
			select = #2f3549
		}
	}
	separator
	{
		color = #3b4261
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
item(type = 'file|dir|back|desktop'
     title = 'MyPanel'
     image = 'C:\MyPanel\MyPanel.exe'
     where = path.exists('C:\MyPanel\MyPanel.exe')
     cmd = 'C:\MyPanel\MyPanel.exe'
     args = sel.path.quote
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
