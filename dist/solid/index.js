import { template as _$template } from "@solidjs/web";
import { getOwner as _$getOwner } from "@solidjs/web";
import { insert as _$insert } from "@solidjs/web";
import { memo as _$memo } from "@solidjs/web";
import { createComponent as _$createComponent } from "@solidjs/web";
import { ref as _$ref } from "@solidjs/web";
import { readShallow as _$readShallow } from "@solidjs/web";
import { className as _$className } from "@solidjs/web";
import { effect as _$effect } from "@solidjs/web";
import { setAttribute as _$setAttribute } from "@solidjs/web";
import { claimElement as _$claimElement } from "@solidjs/web";
import { heldRead as _$heldRead } from "@solidjs/web";
import { delegateEvents as _$delegateEvents } from "@solidjs/web";
var _tmpl$ = /* @__PURE__ */ _$template(`<code>`);
var _tmpl$2 = /* @__PURE__ */ _$template(`<strong>`);
var _tmpl$3 = /* @__PURE__ */ _$template(`<em>`);
var _tmpl$4 = /* @__PURE__ */ _$template(`<del>`);
var _tmpl$5 = /* @__PURE__ */ _$template(`<a target=_blank rel="noopener noreferrer">`);
var _tmpl$6 = /* @__PURE__ */ _$template(`<button type=button>`);
var _tmpl$7 = /* @__PURE__ */ _$template(`<span>`);
var _tmpl$8 = /* @__PURE__ */ _$template(`<code data-file-tree>`);
var _tmpl$9 = /* @__PURE__ */ _$template(`<div><div><span></span><div><!><!></div></div><pre>`);
var _tmpl$10 = /* @__PURE__ */ _$template(`<span data-code-title>`);
var _tmpl$11 = /* @__PURE__ */ _$template(`<span>streaming`);
var _tmpl$12 = /* @__PURE__ */ _$template(`<li><!><!>`);
var _tmpl$13 = /* @__PURE__ */ _$template(`<input type=checkbox disabled>`);
var _tmpl$14 = /* @__PURE__ */ _$template(`<ol>`);
var _tmpl$15 = /* @__PURE__ */ _$template(`<ul>`);
var _tmpl$16 = /* @__PURE__ */ _$template(`<div><table><thead><tr></tr></thead><tbody>`);
var _tmpl$17 = /* @__PURE__ */ _$template(`<th scope=col>`);
var _tmpl$18 = /* @__PURE__ */ _$template(`<tr>`);
var _tmpl$19 = /* @__PURE__ */ _$template(`<td>`);
var _tmpl$20 = /* @__PURE__ */ _$template(`<hr>`);
var _tmpl$21 = /* @__PURE__ */ _$template(`<p>`);
var _tmpl$22 = /* @__PURE__ */ _$template(`<div role=heading>`);
var _tmpl$23 = /* @__PURE__ */ _$template(`<blockquote>`);
var _tmpl$24 = /* @__PURE__ */ _$template(`<div role=note><div>`);
var _tmpl$25 = /* @__PURE__ */ _$template(`<details><summary>`);
var _tmpl$26 = /* @__PURE__ */ _$template(`<div>`);
import { createContext, createMemo, createSignal, For, Match, onCleanup, onSettled, Show, Switch, useContext } from "solid-js";
import { CodeHighlighter, MarkdownSplitter, observeCodeBlockVisibility, parseInline, parseTree } from "../index.js";
import { sanitizeUrl } from "./url.js";
export { sanitizeUrl } from "./url.js";
const ViewContext = createContext();
function inlineOf(node, kind) {
	return node.kind === kind ? node : undefined;
}
function blockOf(block, kind) {
	return block.kind === kind ? block : undefined;
}
function InlineNodes(props) {
	return _$createComponent(For, {
		get each() {
			return props.nodes;
		},
		keyed: false,
		children: (node) => _$createComponent(InlineNode, { get node() {
			return node();
		} })
	});
}
function InlineNode(props) {
	return _$createComponent(Switch, {
		get fallback() {
			return inlineOf(props.node, "text")?.text;
		},
		get children() {
			return [
				_$createComponent(Match, {
					get when() {
						return inlineOf(props.node, "code");
					},
					children: (node) => (() => {
						var _el$ = _tmpl$();
						_$insert(_el$, () => {
							return node().text;
						});
						return _el$;
					})()
				}),
				_$createComponent(Match, {
					get when() {
						return inlineOf(props.node, "strong");
					},
					children: (node) => (() => {
						var _el$2 = _tmpl$2();
						_$insert(_el$2, _$createComponent(InlineNodes, { get nodes() {
							return node().children;
						} }));
						return _el$2;
					})()
				}),
				_$createComponent(Match, {
					get when() {
						return inlineOf(props.node, "em");
					},
					children: (node) => (() => {
						var _el$3 = _tmpl$3();
						_$insert(_el$3, _$createComponent(InlineNodes, { get nodes() {
							return node().children;
						} }));
						return _el$3;
					})()
				}),
				_$createComponent(Match, {
					get when() {
						return inlineOf(props.node, "del");
					},
					children: (node) => (() => {
						var _el$4 = _tmpl$4();
						_$insert(_el$4, _$createComponent(InlineNodes, { get nodes() {
							return node().children;
						} }));
						return _el$4;
					})()
				}),
				_$createComponent(Match, {
					get when() {
						return inlineOf(props.node, "link");
					},
					children: (node) => _$createComponent(InlineLink, { get node() {
						return node();
					} })
				})
			];
		}
	});
}
function InlineLink(props) {
	const view = useContext(ViewContext);
	// An address that is still streaming is styled as a link and leads nowhere yet.
	const href = createMemo(() => props.node.pending ? undefined : view.safeUrl(props.node.href));
	return _$memo(() => {
		return _$memo(() => {
			return !!(props.node.pending || href() !== undefined);
		})() ? (() => {
			var _el$5 = _tmpl$5();
			var _o$ = _$getOwner();
			_$insert(_el$5, _$createComponent(InlineNodes, { get nodes() {
				return props.node.children;
			} }));
			_$effect(() => href(), (_v$, _$p) => {
				_v$ !== _$p && _$setAttribute(_el$5, "href", _v$);
				_$claimElement(_el$5, _o$);
			});
			return _el$5;
		})() : _$createComponent(InlineNodes, { get nodes() {
			return props.node.children;
		} });
	});
}
function InlineText(props) {
	// The block around a text is a new object on every token; the text itself mostly is not.
	const text = createMemo(() => props.text);
	const tail = createMemo(() => props.tail ?? "done");
	const nodes = createMemo(() => parseInline(text(), tail(), () => props.refs()));
	return _$createComponent(InlineNodes, { get nodes() {
		return nodes();
	} });
}
const COPIED_LABEL_MS = 2e3;
/** Reads `text` only when clicked, so code that streams in never touches the button. */
function CopyButton(props) {
	const view = useContext(ViewContext);
	const [label, setLabel] = createSignal("Copy");
	let timer;
	let disposed = false;
	onCleanup(() => {
		disposed = true;
		clearTimeout(timer);
	});
	const show = (next) => {
		if (disposed) return;
		setLabel(next);
		clearTimeout(timer);
		timer = setTimeout(() => setLabel("Copy"), COPIED_LABEL_MS);
	};
	const copy = async () => {
		try {
			await navigator.clipboard.writeText(props.text());
			show("Copied");
		} catch {
			show("Copy failed");
		}
	};
	var _el$6 = _tmpl$6();
	_el$6._$$click = () => void copy();
	_$insert(_el$6, label);
	_$effect(() => _$readShallow(view.cls("code-copy")), (_v$, _$p) => {
		_$className(_el$6, _v$, _$p);
	});
	return _el$6;
}
function HighlightedCode(props) {
	let element;
	const [visible, setVisible] = createSignal(false);
	const language = createMemo(() => props.language);
	const highlighter = createMemo(() => new CodeHighlighter(language()));
	const lines = createMemo(() => visible() ? highlighter().update(props.code) : undefined);
	onSettled(() => {
		if (element === undefined) return;
		// onCleanup is forbidden inside onSettled; the returned function is its cleanup.
		return observeCodeBlockVisibility(element, () => {
			setVisible(true);
		});
	});
	var _el$7 = _tmpl$();
	var _ref$ = element;
	typeof _ref$ === "function" || Array.isArray(_ref$) ? _$ref(() => {
		return _ref$;
	}, _el$7) : element = _el$7;
	_$insert(_el$7, (() => {
		var _c$ = _$memo(() => {
			return !!lines();
		});
		return () => {
			return _c$() ? _$createComponent(
				For,
				// Keyed by the line itself: a finished line stays the same array, and so the same nodes.
				{
					get each() {
						return lines();
					},
					children: (line, index) => [_$memo(() => {
						return index() > 0 ? "\n" : "";
					}), _$createComponent(For, {
						each: line,
						children: (token) => token.scope === undefined ? token.text : (() => {
							var _el$8 = _tmpl$7();
							_$insert(_el$8, () => {
								return token.text;
							});
							_$effect(() => token.scope, (_v$, _$p) => {
								_v$ !== _$p && _$setAttribute(_el$8, "data-token", _v$);
							});
							return _el$8;
						})()
					})]
				}
			) : props.code;
		};
	})());
	return _el$7;
}
function FileTree(props) {
	const view = useContext(ViewContext);
	const rows = createMemo(() => parseTree(props.source));
	var _el$9 = _tmpl$8();
	_$insert(_el$9, _$createComponent(For, {
		get each() {
			return rows();
		},
		keyed: false,
		children: (row, index) => [
			index > 0 ? "\n" : "",
			(() => {
				var _el$10 = _tmpl$7();
				_$insert(_el$10, () => {
					return row().guide;
				});
				_$effect(() => _$readShallow(view.cls("tree-guide")), (_v$, _$p) => {
					_$className(_el$10, _v$, _$p);
				});
				return _el$10;
			})(),
			(() => {
				var _el$11 = _tmpl$7();
				_$insert(_el$11, () => {
					return row().name;
				});
				_$effect(() => _$readShallow(row().directory ? view.cls("tree-directory") : undefined), (_v$, _$p) => {
					_$className(_el$11, _v$, _$p);
				});
				return _el$11;
			})(),
			(() => {
				var _el$12 = _tmpl$7();
				_$insert(_el$12, () => {
					return row().gap + row().comment;
				});
				_$effect(() => _$readShallow(view.cls("tree-comment")), (_v$, _$p) => {
					_$className(_el$12, _v$, _$p);
				});
				return _el$12;
			})()
		]
	}));
	return _el$9;
}
function CodeBlock(props) {
	const view = useContext(ViewContext);
	var _el$13 = _tmpl$9();
	var _el$14 = _el$13.firstChild;
	var _el$15 = _el$14.firstChild;
	var _el$16 = _el$15.nextSibling;
	var _el$17 = _el$16.firstChild;
	var _el$18 = _el$17.nextSibling;
	var _el$19 = _el$14.nextSibling;
	_$insert(_el$15, () => {
		return props.block.language || "text";
	});
	_$insert(_el$14, _$createComponent(Show, {
		get when() {
			return props.block.title;
		},
		children: (title) => (() => {
			var _el$20 = _tmpl$10();
			_$insert(_el$20, title);
			_$effect(() => _$readShallow(view.cls("code-title")), (_v$, _$p) => {
				_$className(_el$20, _v$, _$p);
			});
			return _el$20;
		})()
	}), _el$16);
	_$insert(_el$16, (() => {
		var _c$2 = _$memo(() => {
			return !!(view.streaming() && !props.block.closed);
		});
		return () => {
			return _c$2() ? (() => {
				var _el$21 = _tmpl$11();
				_$effect(() => _$readShallow(view.cls("code-status")), (_v$, _$p) => {
					_$className(_el$21, _v$, _$p);
				});
				return _el$21;
			})() : void 0;
		};
	})(), _el$17);
	_$insert(_el$16, _$createComponent(CopyButton, { text: () => props.block.code }), _el$18);
	_$insert(_el$19, (() => {
		var _c$3 = _$memo(() => {
			return props.block.language.toLowerCase() === "tree";
		});
		return () => {
			return _c$3() ? _$createComponent(FileTree, { get source() {
				return props.block.code;
			} }) : _$createComponent(HighlightedCode, {
				get code() {
					return props.block.code;
				},
				get language() {
					return props.block.language;
				}
			});
		};
	})());
	_$effect(() => {
		return {
			e: _$readShallow(view.cls("code-surface")),
			t: _$readShallow(view.cls("code-header")),
			a: _$readShallow(view.cls("code-language")),
			o: _$readShallow(view.cls("code-actions"))
		};
	}, ({ e, t, a, o }, _p$) => {
		_$className(_el$13, e, _p$?.e);
		_$className(_el$14, t, _p$?.t);
		_$className(_el$15, a, _p$?.a);
		_$className(_el$16, o, _p$?.o);
	});
	return _el$13;
}
function ListItems(props) {
	const view = useContext(ViewContext);
	return _$createComponent(For, {
		get each() {
			return props.items;
		},
		keyed: false,
		children: (item) => (() => {
			var _el$22 = _tmpl$12();
			var _el$23 = _el$22.firstChild;
			var _el$24 = _el$23.nextSibling;
			_$insert(_el$22, (() => {
				var _c$4 = _$memo(() => {
					return item().checked !== undefined;
				});
				return () => {
					return _c$4() ? (() => {
						var _el$25 = _tmpl$13();
						_$effect(() => {
							return {
								e: item().checked === true,
								t: item().checked === true ? "Done" : "To do",
								a: _$heldRead()
							};
						}, ({ e, t, a }, _p$) => {
							(e !== _p$?.e || !a) && (_el$25.checked = e);
							t !== _p$?.t && _$setAttribute(_el$25, "aria-label", t);
						});
						return _el$25;
					})() : void 0;
				};
			})(), _el$23);
			_$insert(_el$22, _$createComponent(Blocks, {
				get blocks() {
					return item().blocks;
				},
				get tight() {
					return props.tight;
				},
				get refs() {
					return props.refs;
				}
			}), _el$24);
			_$effect(() => _$readShallow(item().checked === undefined ? undefined : view.cls("task")), (_v$, _$p) => {
				_$className(_el$22, _v$, _$p);
			});
			return _el$22;
		})()
	});
}
function List(props) {
	return _$memo(() => {
		return _$memo(() => {
			return !!props.block.ordered;
		})() ? (() => {
			var _el$26 = _tmpl$14();
			_$insert(_el$26, _$createComponent(ListItems, {
				get items() {
					return props.block.items;
				},
				get tight() {
					return props.block.tight;
				},
				get refs() {
					return props.refs;
				}
			}));
			_$effect(() => props.block.start, (_v$, _$p) => {
				_v$ !== _$p && _$setAttribute(_el$26, "start", _v$);
			});
			return _el$26;
		})() : (() => {
			var _el$27 = _tmpl$15();
			_$insert(_el$27, _$createComponent(ListItems, {
				get items() {
					return props.block.items;
				},
				get tight() {
					return props.block.tight;
				},
				get refs() {
					return props.refs;
				}
			}));
			return _el$27;
		})();
	});
}
function Table(props) {
	const view = useContext(ViewContext);
	const align = (column) => view.cls(`align-${props.block.align[column] ?? "left"}`);
	var _el$28 = _tmpl$16();
	var _el$29 = _el$28.firstChild;
	var _el$30 = _el$29.firstChild;
	var _el$31 = _el$30.firstChild;
	var _el$32 = _el$30.nextSibling;
	_$insert(_el$31, _$createComponent(For, {
		get each() {
			return props.block.header;
		},
		keyed: false,
		children: (cell, column) => (() => {
			var _el$33 = _tmpl$17();
			_$insert(_el$33, _$createComponent(InlineText, {
				get text() {
					return cell();
				},
				get refs() {
					return props.refs;
				}
			}));
			_$effect(() => _$readShallow(align(column)), (_v$, _$p) => {
				_$className(_el$33, _v$, _$p);
			});
			return _el$33;
		})()
	}));
	_$insert(_el$32, _$createComponent(For, {
		get each() {
			return props.block.rows;
		},
		keyed: false,
		children: (row) => (() => {
			var _el$34 = _tmpl$18();
			_$insert(_el$34, _$createComponent(For, {
				get each() {
					return row();
				},
				keyed: false,
				children: (cell, column) => (() => {
					var _el$35 = _tmpl$19();
					_$insert(_el$35, _$createComponent(InlineText, {
						get text() {
							return cell();
						},
						get refs() {
							return props.refs;
						}
					}));
					_$effect(() => _$readShallow(align(column)), (_v$, _$p) => {
						_$className(_el$35, _v$, _$p);
					});
					return _el$35;
				})()
			}));
			return _el$34;
		})()
	}));
	_$effect(() => _$readShallow(view.cls("table")), (_v$, _$p) => {
		_$className(_el$28, _v$, _$p);
	});
	return _el$28;
}
const ALERT_TITLES = {
	note: "Note",
	tip: "Tip",
	important: "Important",
	warning: "Warning",
	caution: "Caution"
};
function BlockView(props) {
	const view = useContext(ViewContext);
	return _$createComponent(Switch, { get children() {
		return [
			_$createComponent(Match, {
				get when() {
					return blockOf(props.block, "paragraph");
				},
				children: (b) => (() => {
					var _el$37 = _tmpl$21();
					_$insert(_el$37, _$createComponent(InlineText, {
						get text() {
							return b().text;
						},
						get tail() {
							return b().tail;
						},
						get refs() {
							return props.refs;
						}
					}));
					_$effect(() => {
						return {
							e: b().tail === undefined ? undefined : "",
							t: _$readShallow([view.cls("prose"), props.tight ? view.cls("tight") : ""])
						};
					}, ({ e, t }, _p$) => {
						e !== _p$?.e && _$setAttribute(_el$37, "data-streaming", e);
						_$className(_el$37, t, _p$?.t);
					});
					return _el$37;
				})()
			}),
			_$createComponent(Match, {
				get when() {
					return blockOf(props.block, "heading");
				},
				children: (b) => (() => {
					var _el$38 = _tmpl$22();
					_$insert(_el$38, _$createComponent(InlineText, {
						get text() {
							return b().text;
						},
						get tail() {
							return b().tail;
						},
						get refs() {
							return props.refs;
						}
					}));
					_$effect(() => {
						return {
							e: b().level,
							t: b().tail === undefined ? undefined : "",
							a: _$readShallow([view.cls("prose"), view.cls("heading")])
						};
					}, ({ e, t, a }, _p$) => {
						e !== _p$?.e && _$setAttribute(_el$38, "aria-level", e);
						t !== _p$?.t && _$setAttribute(_el$38, "data-streaming", t);
						_$className(_el$38, a, _p$?.a);
					});
					return _el$38;
				})()
			}),
			_$createComponent(Match, {
				get when() {
					return blockOf(props.block, "code");
				},
				children: (b) => _$createComponent(CodeBlock, { get block() {
					return b();
				} })
			}),
			_$createComponent(Match, {
				get when() {
					return blockOf(props.block, "list");
				},
				children: (b) => _$createComponent(List, {
					get block() {
						return b();
					},
					get refs() {
						return props.refs;
					}
				})
			}),
			_$createComponent(Match, {
				get when() {
					return blockOf(props.block, "table");
				},
				children: (b) => _$createComponent(Table, {
					get block() {
						return b();
					},
					get refs() {
						return props.refs;
					}
				})
			}),
			_$createComponent(Match, {
				get when() {
					return blockOf(props.block, "blockquote");
				},
				children: (b) => (() => {
					var _el$39 = _tmpl$23();
					_$insert(_el$39, _$createComponent(Blocks, {
						get blocks() {
							return b().blocks;
						},
						get refs() {
							return props.refs;
						}
					}));
					return _el$39;
				})()
			}),
			_$createComponent(Match, {
				get when() {
					return blockOf(props.block, "alert");
				},
				children: (b) => (() => {
					var _el$40 = _tmpl$24();
					var _el$41 = _el$40.firstChild;
					_$insert(_el$41, _$createComponent(InlineText, {
						get text() {
							return b().title || ALERT_TITLES[b().alert];
						},
						get refs() {
							return props.refs;
						}
					}));
					_$insert(_el$40, _$createComponent(Blocks, {
						get blocks() {
							return b().blocks;
						},
						get refs() {
							return props.refs;
						}
					}), null);
					_$effect(() => {
						return {
							e: b().alert,
							t: _$readShallow(view.cls("alert")),
							a: _$readShallow(view.cls("alert-title"))
						};
					}, ({ e, t, a }, _p$) => {
						e !== _p$?.e && _$setAttribute(_el$40, "data-alert", e);
						_$className(_el$40, t, _p$?.t);
						_$className(_el$41, a, _p$?.a);
					});
					return _el$40;
				})()
			}),
			_$createComponent(Match, {
				get when() {
					return blockOf(props.block, "details");
				},
				children: (b) => (() => {
					var _el$42 = _tmpl$25();
					var _el$43 = _el$42.firstChild;
					_$insert(_el$43, _$createComponent(InlineText, {
						get text() {
							return b().summary || "Details";
						},
						get refs() {
							return props.refs;
						}
					}));
					_$insert(_el$42, _$createComponent(Blocks, {
						get blocks() {
							return b().blocks;
						},
						get refs() {
							return props.refs;
						}
					}), null);
					_$effect(() => b().open, (_v$) => {
						_$setAttribute(_el$42, "open", _v$);
					});
					return _el$42;
				})()
			}),
			_$createComponent(Match, {
				get when() {
					return props.block.kind === "rule";
				},
				get children() {
					return _tmpl$20();
				}
			})
		];
	} });
}
function Blocks(props) {
	return _$createComponent(For, {
		get each() {
			return props.blocks;
		},
		keyed: (block) => block.id,
		children: (block) => _$createComponent(BlockView, {
			get block() {
				return block();
			},
			get tight() {
				return props.tight === true;
			},
			get refs() {
				return props.refs;
			}
		})
	});
}
/**
* GitHub-flavoured Markdown for text that may still be streaming. Finished blocks keep their
* objects and their DOM; only the last one is parsed again, with its open ends healed. Raw HTML
* is text and images are never fetched.
*/
export function MarkdownView(props) {
	const splitter = new MarkdownSplitter();
	const split = createMemo(() => splitter.update(props.text, props.streaming === true));
	const refs = createMemo(() => split().refs);
	const view = {
		cls: (name) => `${props.classPrefix ?? "toshi"}-${name}`,
		safeUrl: (url) => (props.sanitizeUrl ?? sanitizeUrl)(url) ?? undefined,
		streaming: () => props.streaming === true
	};
	return _$createComponent(ViewContext, {
		value: view,
		get children() {
			var _el$44 = _tmpl$26();
			_$insert(_el$44, _$createComponent(Blocks, {
				get blocks() {
					return split().blocks;
				},
				refs: () => refs()
			}));
			_$effect(() => _$readShallow(view.cls("markdown")), (_v$, _$p) => {
				_$className(_el$44, _v$, _$p);
			});
			return _el$44;
		}
	});
}
_$delegateEvents(["click"]);
